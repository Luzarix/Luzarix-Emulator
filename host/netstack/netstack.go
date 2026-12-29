// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"io"
	"log"
	"net"
	"net/netip"
	"sync"
	"sync/atomic"
	"time"

	"gvisor.dev/gvisor/pkg/tcpip"
	"gvisor.dev/gvisor/pkg/tcpip/adapters/gonet"
	"gvisor.dev/gvisor/pkg/tcpip/link/channel"
	"gvisor.dev/gvisor/pkg/tcpip/link/ethernet"
	"gvisor.dev/gvisor/pkg/tcpip/network/arp"
	"gvisor.dev/gvisor/pkg/tcpip/network/ipv4"
	"gvisor.dev/gvisor/pkg/tcpip/stack"
	"gvisor.dev/gvisor/pkg/tcpip/transport/icmp"
	"gvisor.dev/gvisor/pkg/tcpip/transport/tcp"
	"gvisor.dev/gvisor/pkg/tcpip/transport/udp"
	"gvisor.dev/gvisor/pkg/waiter"
)

const (
	nicID      = 1
	mtu        = 1500
	udpIdle    = 60 * time.Second
	dnsUDPIdle = 20 * time.Second
)

// Stats: what `stats` reports (LVMP `net.stats` adds them up).
type Stats struct {
	RxBytes        atomic.Uint64 // guest -> host frames
	TxBytes        atomic.Uint64 // host -> guest frames
	TCPConnections atomic.Int64  // open
	UDPFlows       atomic.Int64  // open
	DNSQueries     atomic.Uint64
	Dropped        atomic.Uint64 // packets and flows that could not go out (no route past the proxy, refused)
	Failed         atomic.Uint64 // connections the upstream refused or could not reach
}

// Netstack: the device's network behind its virtio-net frames.
type Netstack struct {
	stack    *stack.Stack
	link     *channel.Endpoint
	upstream atomic.Pointer[Upstream]
	stats    Stats

	mu    sync.Mutex
	flows map[io.Closer]struct{}
}

func NewNetstack(upstream *Upstream) (*Netstack, error) {
	n := &Netstack{flows: map[io.Closer]struct{}{}}
	n.upstream.Store(upstream)
	n.link = channel.New(1024, mtu, tcpip.LinkAddress(gatewayMAC[:]))
	s := stack.New(stack.Options{
		NetworkProtocols:   []stack.NetworkProtocolFactory{ipv4.NewProtocol, arp.NewProtocol},
		TransportProtocols: []stack.TransportProtocolFactory{tcp.NewProtocol, udp.NewProtocol, icmp.NewProtocol4},
	})
	if err := s.CreateNIC(nicID, ethernet.New(n.link)); err != nil {
		return nil, errorf("create NIC: %v", err)
	}
	for _, addr := range []netip.Addr{gatewayAddr, dnsAddr} {
		protocolAddr := tcpip.ProtocolAddress{Protocol: ipv4.ProtocolNumber, AddressWithPrefix: netip.PrefixFrom(addr, 24)}
		if err := s.AddProtocolAddress(nicID, protocolAddr, stack.AddressProperties{}); err != nil {
			return nil, errorf("address %s: %v", addr, err)
		}
	}
	// Accept packets to any destination and answer from it: every flow ends here.
	if err := s.SetPromiscuousMode(nicID, true); err != nil {
		return nil, errorf("promiscuous: %v", err)
	}
	if err := s.SetSpoofing(nicID, true); err != nil {
		return nil, errorf("spoofing: %v", err)
	}
	s.SetRouteTable([]tcpip.Route{{Destination: netip.MustParsePrefix("0.0.0.0/0"), NIC: nicID}})
	sack := tcpip.TCPSACKEnabled(true)
	s.SetTransportProtocolOption(tcp.ProtocolNumber, &sack)
	moderate := tcpip.TCPModerateReceiveBufferOption(true)
	s.SetTransportProtocolOption(tcp.ProtocolNumber, &moderate)

	tcpForwarder := tcp.NewForwarder(s, 0, 4096, n.handleTCP)
	s.SetTransportProtocolHandler(tcp.ProtocolNumber, tcpForwarder.HandlePacket)
	udpForwarder := udp.NewForwarder(s, n.handleUDP)
	s.SetTransportProtocolHandler(udp.ProtocolNumber, udpForwarder.HandlePacket)
	n.stack = s
	return n, nil
}

// SetUpstream changes the device's proxy: new connections use it, the open ones are closed.
func (n *Netstack) SetUpstream(u *Upstream) {
	n.mu.Lock()
	n.upstream.Store(u)
	flows := n.flows
	n.flows = map[io.Closer]struct{}{}
	n.mu.Unlock()
	log.Printf("upstream: %s; open flows that end: %d", u, len(flows))
	// A socket closes when the system is done with it: one that takes long holds up neither the others nor the answer.
	for flow := range flows {
		go func() {
			began := time.Now()
			flow.Close()
			if took := time.Since(began); took > time.Second {
				log.Printf("a flow took %s to close", took)
			}
		}()
	}
}

// track keeps a flow opened through `upstream`, for SetUpstream to close. False: the device got another proxy while
// the flow was being opened, so it may carry nothing.
func (n *Netstack) track(c io.Closer, upstream *Upstream) bool {
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.upstream.Load() != upstream {
		return false
	}
	n.flows[c] = struct{}{}
	return true
}

func (n *Netstack) untrack(c io.Closer) {
	n.mu.Lock()
	delete(n.flows, c)
	n.mu.Unlock()
}

// refused: destinations the device may not reach — the host itself (libslirp's default too) and IPv4 that is not
// unicast.
func refused(dst netip.Addr) bool {
	return dst == gatewayAddr || dst.IsLoopback() || dst.IsMulticast() || dst.IsUnspecified() ||
		dst == netip.MustParseAddr("255.255.255.255")
}

func (n *Netstack) handleTCP(r *tcp.ForwarderRequest) {
	dst := r.ID().Local
	if dst.Addr() == dnsAddr && dst.Port() == 53 {
		if guest := n.acceptTCP(r); guest != nil {
			defer n.stats.TCPConnections.Add(-1)
			defer guest.Close()
			n.serveDNSTCP(guest)
		}
		return
	}
	if refused(dst.Addr()) || dst.Addr() == dnsAddr {
		n.stats.Dropped.Add(1)
		r.Complete(true)
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), dialTimeout)
	defer cancel()
	upstream := n.upstream.Load()
	conn, err := upstream.DialTCP(ctx, dst.String())
	if err != nil {
		n.stats.Failed.Add(1)
		log.Printf("tcp %s: %v", dst, err)
		r.Complete(true)
		return
	}
	guest := n.acceptTCP(r)
	if guest == nil {
		conn.Close()
		return
	}
	defer n.stats.TCPConnections.Add(-1)
	pair := &closePair{guest, conn}
	defer pair.Close()
	if n.track(pair, upstream) {
		defer n.untrack(pair)
		relayTCP(guest, conn)
	}
}

// acceptTCP finishes the guest's handshake and counts the connection; nil: the guest gave it up.
func (n *Netstack) acceptTCP(r *tcp.ForwarderRequest) *gonet.TCPConn {
	var wq waiter.Queue
	ep, err := r.CreateEndpoint(&wq)
	if err != nil {
		r.Complete(true)
		return nil
	}
	r.Complete(false)
	ep.SocketOptions().SetKeepAlive(true)
	n.stats.TCPConnections.Add(1)
	return gonet.NewTCPConn(&wq, ep)
}

type closePair struct{ a, b net.Conn }

func (p *closePair) Close() error {
	p.a.Close()
	return p.b.Close()
}

func relayTCP(guest *gonet.TCPConn, upstream net.Conn) {
	done := make(chan struct{}, 2)
	go func() {
		_, _ = io.Copy(upstream, guest)
		if tc, ok := upstream.(interface{ CloseWrite() error }); ok {
			_ = tc.CloseWrite()
		}
		done <- struct{}{}
	}()
	go func() {
		_, _ = io.Copy(guest, upstream)
		_ = guest.CloseWrite()
		done <- struct{}{}
	}()
	<-done
	<-done
}

func (n *Netstack) handleUDP(r *udp.ForwarderRequest) bool {
	dst := r.ID().Local
	isDNS := dst.Addr() == dnsAddr && dst.Port() == 53
	upstream := n.upstream.Load()
	if !isDNS && (refused(dst.Addr()) || dst.Addr() == dnsAddr || !upstream.CarriesUDP()) {
		// No UDP past a proxy that cannot carry it: dropped, never sent around it.
		n.stats.Dropped.Add(1)
		return true
	}
	var wq waiter.Queue
	ep, err := r.CreateEndpoint(&wq)
	if err != nil {
		n.stats.Dropped.Add(1)
		return true
	}
	guest := gonet.NewUDPConn(&wq, ep)
	if isDNS {
		go n.serveDNSUDP(guest)
	} else {
		go n.relayUDP(guest, upstream, dst)
	}
	return true
}

func (n *Netstack) relayUDP(guest *gonet.UDPConn, upstream *Upstream, dst netip.AddrPort) {
	defer guest.Close()
	ctx, cancel := context.WithTimeout(context.Background(), dialTimeout)
	flow, err := upstream.DialUDP(ctx, dst)
	cancel()
	if err != nil {
		n.stats.Failed.Add(1)
		log.Printf("udp %s: %v", dst, err)
		return
	}
	pair := &udpPair{guest, flow}
	defer pair.Close()
	if !n.track(pair, upstream) {
		return
	}
	defer n.untrack(pair)
	n.stats.UDPFlows.Add(1)
	defer n.stats.UDPFlows.Add(-1)
	go func() {
		buf := make([]byte, 65535)
		for {
			k, err := flow.Read(buf)
			if err != nil {
				pair.Close()
				return
			}
			if _, err := guest.Write(buf[:k]); err != nil {
				return
			}
		}
	}()
	buf := make([]byte, 65535)
	for {
		_ = guest.SetReadDeadline(time.Now().Add(udpIdle))
		k, err := guest.Read(buf)
		if err != nil {
			return
		}
		if err := flow.Write(buf[:k]); err != nil {
			return
		}
	}
}

type udpPair struct {
	guest *gonet.UDPConn
	flow  UDPFlow
}

func (p *udpPair) Close() error {
	p.guest.Close()
	return p.flow.Close()
}

func (n *Netstack) serveDNSUDP(guest *gonet.UDPConn) {
	defer guest.Close()
	buf := make([]byte, 65535)
	for {
		_ = guest.SetReadDeadline(time.Now().Add(dnsUDPIdle))
		k, err := guest.Read(buf)
		if err != nil {
			return
		}
		query := append([]byte(nil), buf[:k]...)
		go func() {
			if answer := n.answer(query); answer != nil {
				_, _ = guest.Write(answer)
			}
		}()
	}
}

func (n *Netstack) serveDNSTCP(guest net.Conn) {
	for {
		_ = guest.SetReadDeadline(time.Now().Add(dnsUDPIdle))
		query, err := readTCPMessage(guest)
		if err != nil {
			return
		}
		answer := n.answer(query)
		if answer == nil {
			return
		}
		framed := append([]byte{byte(len(answer) >> 8), byte(len(answer))}, answer...)
		if _, err := guest.Write(framed); err != nil {
			return
		}
	}
}

// answer resolves one query; SERVFAIL when no resolver answered (with a proxy: never the host's resolver).
func (n *Netstack) answer(query []byte) []byte {
	n.stats.DNSQueries.Add(1)
	answer, err := resolve(context.Background(), n.upstream.Load(), query)
	if err != nil {
		log.Printf("dns: %v", err)
		return servfail(query)
	}
	return answer
}

type netstackError string

func (e netstackError) Error() string { return string(e) }

func errorf(format string, args ...any) error {
	return netstackError(sprintf(format, args...))
}
