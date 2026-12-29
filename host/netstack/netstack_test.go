// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"encoding/binary"
	"errors"
	"io"
	"net"
	"net/netip"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"gvisor.dev/gvisor/pkg/buffer"
	"gvisor.dev/gvisor/pkg/tcpip"
	"gvisor.dev/gvisor/pkg/tcpip/adapters/gonet"
	"gvisor.dev/gvisor/pkg/tcpip/link/channel"
	"gvisor.dev/gvisor/pkg/tcpip/link/ethernet"
	"gvisor.dev/gvisor/pkg/tcpip/network/arp"
	"gvisor.dev/gvisor/pkg/tcpip/network/ipv4"
	"gvisor.dev/gvisor/pkg/tcpip/stack"
	"gvisor.dev/gvisor/pkg/tcpip/transport/tcp"
	"gvisor.dev/gvisor/pkg/tcpip/transport/udp"
)

func TestParseUpstream(t *testing.T) {
	u, err := ParseUpstream("socks5://user:secret@proxy.example:1080")
	if err != nil || u.Kind != "socks5" || u.Host != "proxy.example" || u.Port != 1080 || u.Password != "secret" {
		t.Fatalf("got %+v, %v", u, err)
	}
	if strings.Contains(u.String(), "secret") || strings.Contains(redact("socks5://user:secret@h:1"), "secret") {
		t.Fatal("a password is shown")
	}
	if u, err := ParseUpstream(""); u != nil || err != nil {
		t.Fatal("an empty url is direct")
	}
	for _, bad := range []string{"ftp://h:1", "socks5://h", "http://:80"} {
		if _, err := ParseUpstream(bad); err == nil {
			t.Fatalf("%s accepted", bad)
		}
	}
	if !(*Upstream)(nil).CarriesUDP() || (&Upstream{Kind: "http"}).CarriesUDP() || !(&Upstream{Kind: "socks5"}).CarriesUDP() {
		t.Fatal("UDP carriers")
	}
}

func TestDHCPOfferAndAck(t *testing.T) {
	for _, kind := range []struct{ request, reply byte }{{1, 2}, {3, 5}} {
		reply := dhcpReply(dhcpRequestFrame(kind.request))
		if reply == nil {
			t.Fatalf("no reply to %d", kind.request)
		}
		bootp := reply[14+20+8:]
		if dhcpMessageType(bootp[240:]) != kind.reply {
			t.Fatalf("reply type %d", dhcpMessageType(bootp[240:]))
		}
		if !bytes.Equal(bootp[16:20], []byte{10, 0, 2, 15}) || !bytes.Equal(bootp[4:8], []byte{1, 2, 3, 4}) {
			t.Fatal("yiaddr or xid")
		}
		if ipChecksum(reply[14:34]) != 0 {
			t.Fatal("IPv4 header checksum")
		}
	}
	if dhcpReply(dhcpRequestFrame(7)) != nil {
		t.Fatal("RELEASE needs no answer")
	}
}

func dhcpRequestFrame(kind byte) []byte {
	bootp := make([]byte, 240)
	bootp[0], bootp[1], bootp[2] = 1, 1, 6
	copy(bootp[4:8], []byte{1, 2, 3, 4})
	copy(bootp[28:34], []byte{0x52, 0x54, 0, 1, 2, 3})
	binary.BigEndian.PutUint32(bootp[236:240], 0x63825363)
	payload := append(bootp, 53, 1, kind, 255)
	udp := make([]byte, 8)
	binary.BigEndian.PutUint16(udp[0:2], 68)
	binary.BigEndian.PutUint16(udp[2:4], 67)
	ip := make([]byte, 20)
	ip[0], ip[9] = 0x45, 17
	frame := make([]byte, 14)
	binary.BigEndian.PutUint16(frame[12:14], 0x0800)
	return append(append(append(frame, ip...), udp...), payload...)
}

func TestCompleteChecksum(t *testing.T) {
	frame := []byte{0, 0, 0x12, 0x34, 0, 0, 0x56, 0x78}
	completeChecksum(frame, 0, 4)
	if ipChecksum(frame) != 0 {
		t.Fatal("the completed sum does not verify")
	}
}

// messagePipe: two ends that keep message boundaries, as crosvm's frame pipe does.
type messageEnd struct {
	in     chan []byte
	out    chan []byte
	closed chan struct{}
	once   *sync.Once
}

func messagePipe() (*messageEnd, *messageEnd) {
	a, b := make(chan []byte, 1024), make(chan []byte, 1024)
	closed, once := make(chan struct{}), &sync.Once{}
	return &messageEnd{a, b, closed, once}, &messageEnd{b, a, closed, once}
}

func (m *messageEnd) Read(p []byte) (int, error) {
	select {
	case msg := <-m.in:
		return copy(p, msg), nil
	case <-m.closed:
		return 0, io.EOF
	}
}

func (m *messageEnd) Write(p []byte) (int, error) {
	select {
	case m.out <- append([]byte(nil), p...):
		return len(p), nil
	case <-m.closed:
		return 0, io.ErrClosedPipe
	}
}

func (m *messageEnd) Close() { m.once.Do(func() { close(m.closed) }) }

// guestStack: an IPv4 stack with the guest's address behind the message pipe, as Android behind virtio-net.
func guestStack(t *testing.T, end *messageEnd) *stack.Stack {
	link := channel.New(256, mtu, tcpip.LinkAddress([]byte{0x52, 0x54, 0, 0x12, 0x34, 0x56}))
	s := stack.New(stack.Options{
		NetworkProtocols:   []stack.NetworkProtocolFactory{ipv4.NewProtocol, arp.NewProtocol},
		TransportProtocols: []stack.TransportProtocolFactory{tcp.NewProtocol, udp.NewProtocol},
	})
	if err := s.CreateNIC(1, ethernet.New(link)); err != nil {
		t.Fatal(err)
	}
	s.AddProtocolAddress(1, tcpip.ProtocolAddress{Protocol: ipv4.ProtocolNumber,
		AddressWithPrefix: netip.PrefixFrom(guestAddr, 24)}, stack.AddressProperties{})
	s.SetRouteTable([]tcpip.Route{{Destination: netip.MustParsePrefix("0.0.0.0/0"), Gateway: gatewayAddr, NIC: 1}})
	go func() {
		for {
			pkt := link.ReadContext(context.Background())
			if pkt == nil {
				return
			}
			view := pkt.ToView()
			message := append(make([]byte, vnetHeaderSize), view.AsSlice()...)
			view.Release()
			pkt.DecRef()
			if _, err := end.Write(message); err != nil {
				return
			}
		}
	}()
	go func() {
		buf := make([]byte, maxMessage)
		for {
			k, err := end.Read(buf)
			if err != nil {
				return
			}
			pkt := stack.NewPacketBuffer(stack.PacketBufferOptions{
				Payload: buffer.MakeWithData(append([]byte(nil), buf[vnetHeaderSize:k]...))})
			link.InjectInbound(0, pkt)
			pkt.DecRef()
		}
	}()
	return s
}

// fakeProxy answers HTTP CONNECT, SOCKS4 and SOCKS5 (CONNECT and UDP ASSOCIATE) and echoes what goes through it,
// recording the destinations asked for.
type fakeProxy struct {
	listener net.Listener
	udp      *net.UDPConn
	mu       sync.Mutex
	asked    []string
	auth     atomic.Bool
	resolves atomic.Bool // answers DNS questions over UDP
	// What stands behind the proxy; nil: it echoes.
	behind func(dst string, c net.Conn)
}

func newFakeProxy(t *testing.T) *fakeProxy {
	l, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	u, err := net.ListenUDP("udp", &net.UDPAddr{IP: net.IPv4(127, 0, 0, 1)})
	if err != nil {
		t.Fatal(err)
	}
	p := &fakeProxy{listener: l, udp: u}
	go p.serveTCP()
	go p.serveUDP()
	t.Cleanup(func() { l.Close(); u.Close() })
	return p
}

func (p *fakeProxy) port() uint16 { return uint16(p.listener.Addr().(*net.TCPAddr).Port) }

func (p *fakeProxy) record(dst string) {
	p.mu.Lock()
	p.asked = append(p.asked, dst)
	p.mu.Unlock()
}

func (p *fakeProxy) serveTCP() {
	for {
		c, err := p.listener.Accept()
		if err != nil {
			return
		}
		go p.handle(c)
	}
}

func (p *fakeProxy) handle(c net.Conn) {
	defer c.Close()
	first := make([]byte, 1)
	if _, err := io.ReadFull(c, first); err != nil {
		return
	}
	dst := ""
	switch first[0] {
	case 'C': // HTTP CONNECT
		head := make([]byte, 0, 256)
		buf := make([]byte, 1)
		for !bytes.HasSuffix(head, []byte("\r\n\r\n")) {
			if _, err := c.Read(buf); err != nil {
				return
			}
			head = append(head, buf[0])
		}
		dst = strings.Fields(string(head))[1]
		p.record("http " + dst)
		io.WriteString(c, "HTTP/1.1 200 Connection established\r\n\r\n")
	case 4: // SOCKS4
		rest := make([]byte, 7)
		io.ReadFull(c, rest)
		for b := make([]byte, 1); ; {
			if _, err := c.Read(b); err != nil || b[0] == 0 {
				break
			}
		}
		dst = netip.AddrPortFrom(netip.AddrFrom4([4]byte(rest[3:7])), binary.BigEndian.Uint16(rest[1:3])).String()
		p.record("socks4 " + dst)
		c.Write([]byte{0, 0x5a, 0, 0, 0, 0, 0, 0})
	case 5: // SOCKS5
		n := make([]byte, 1)
		io.ReadFull(c, n)
		io.ReadFull(c, make([]byte, n[0]))
		if p.auth.Load() {
			c.Write([]byte{5, 2})
			v := make([]byte, 2)
			io.ReadFull(c, v)
			io.ReadFull(c, make([]byte, v[1]))
			io.ReadFull(c, v[:1])
			io.ReadFull(c, make([]byte, v[0]))
			c.Write([]byte{1, 0})
		} else {
			c.Write([]byte{5, 0})
		}
		req := make([]byte, 10)
		io.ReadFull(c, req)
		dst = netip.AddrPortFrom(netip.AddrFrom4([4]byte(req[4:8])), binary.BigEndian.Uint16(req[8:10])).String()
		if req[1] == 3 {
			p.record("socks5-udp")
			relay := p.udp.LocalAddr().(*net.UDPAddr).AddrPort()
			reply := []byte{5, 0, 0, 1, 0, 0, 0, 0}
			c.Write(binary.BigEndian.AppendUint16(reply, relay.Port()))
			io.Copy(io.Discard, c)
			return
		}
		p.record("socks5 " + dst)
		c.Write([]byte{5, 0, 0, 1, 0, 0, 0, 0, 0, 0})
	default:
		return
	}
	if p.behind != nil {
		p.behind(dst, c)
		return
	}
	io.Copy(c, c) // echo
}

func (p *fakeProxy) serveUDP() {
	buf := make([]byte, 65535)
	for {
		k, from, err := p.udp.ReadFromUDPAddrPort(buf)
		if err != nil {
			return
		}
		p.record("udp-datagram " + netip.AddrPortFrom(netip.AddrFrom4([4]byte(buf[4:8])), binary.BigEndian.Uint16(buf[8:10])).String())
		if p.resolves.Load() {
			buf[10+2] |= 0x80 // a DNS answer
		}
		p.udp.WriteToUDPAddrPort(buf[:k], from) // echo with the same header
	}
}

func startDevice(t *testing.T, upstream *Upstream) (*Netstack, *stack.Stack) {
	n, err := NewNetstack(upstream)
	if err != nil {
		t.Fatal(err)
	}
	hostEnd, guestEnd := messagePipe()
	t.Cleanup(hostEnd.Close)
	go n.serveLink(context.Background(), hostEnd)
	return n, guestStack(t, guestEnd)
}

func echoTCP(t *testing.T, guest *stack.Stack, dst string) error {
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	conn, err := gonet.DialContextTCP(ctx, guest, tcpip.FullAddress{NIC: 1, Addr: netip.MustParseAddrPort(dst).Addr(),
		Port: netip.MustParseAddrPort(dst).Port()}, ipv4.ProtocolNumber)
	if err != nil {
		return err
	}
	defer conn.Close()
	conn.SetDeadline(time.Now().Add(10 * time.Second))
	want := []byte("hello through the proxy")
	if _, err := conn.Write(want); err != nil {
		return err
	}
	got := make([]byte, len(want))
	if _, err := io.ReadFull(conn, got); err != nil {
		return err
	}
	if !bytes.Equal(got, want) {
		return errors.New("echo differs")
	}
	return nil
}

func TestTCPThroughEachProxyKind(t *testing.T) {
	proxy := newFakeProxy(t)
	for _, kind := range []string{"http", "socks4", "socks5"} {
		n, guest := startDevice(t, &Upstream{Kind: kind, Host: "127.0.0.1", Port: proxy.port()})
		if err := echoTCP(t, guest, "203.0.113.7:443"); err != nil {
			t.Fatalf("%s: %v", kind, err)
		}
		if n.stats.Failed.Load() != 0 {
			t.Fatalf("%s: failed connections", kind)
		}
	}
	proxy.mu.Lock()
	defer proxy.mu.Unlock()
	want := []string{"http 203.0.113.7:443", "socks4 203.0.113.7:443", "socks5 203.0.113.7:443"}
	if strings.Join(proxy.asked, ",") != strings.Join(want, ",") {
		t.Fatalf("the proxy saw %v", proxy.asked)
	}
}

func TestSocks5WithPasswordAndUDP(t *testing.T) {
	proxy := newFakeProxy(t)
	proxy.auth.Store(true)
	n, guest := startDevice(t, &Upstream{Kind: "socks5", Host: "127.0.0.1", Port: proxy.port(), Username: "u", Password: "p"})
	if err := echoTCP(t, guest, "198.51.100.1:80"); err != nil {
		t.Fatal(err)
	}
	conn, err := gonet.DialUDP(guest, nil, &tcpip.FullAddress{NIC: 1, Addr: netip.MustParseAddr("198.51.100.2"), Port: 4433},
		ipv4.ProtocolNumber)
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	conn.SetDeadline(time.Now().Add(10 * time.Second))
	conn.Write([]byte("quic"))
	got := make([]byte, 16)
	k, err := conn.Read(got)
	if err != nil || string(got[:k]) != "quic" {
		t.Fatalf("udp echo %q, %v", got[:k], err)
	}
	if n.stats.UDPFlows.Load() != 1 {
		t.Fatalf("udp flows %d", n.stats.UDPFlows.Load())
	}
}

func TestNoUDPPastAProxyWithoutIt(t *testing.T) {
	proxy := newFakeProxy(t)
	n, guest := startDevice(t, &Upstream{Kind: "http", Host: "127.0.0.1", Port: proxy.port()})
	conn, err := gonet.DialUDP(guest, nil, &tcpip.FullAddress{NIC: 1, Addr: netip.MustParseAddr("198.51.100.2"), Port: 443},
		ipv4.ProtocolNumber)
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	conn.Write([]byte("leak?"))
	conn.SetReadDeadline(time.Now().Add(1 * time.Second))
	if _, err := conn.Read(make([]byte, 8)); err == nil {
		t.Fatal("an answer came back")
	}
	if n.stats.Dropped.Load() == 0 {
		t.Fatal("the datagram was not dropped")
	}
	proxy.mu.Lock()
	defer proxy.mu.Unlock()
	if len(proxy.asked) != 0 {
		t.Fatalf("the proxy saw %v", proxy.asked)
	}
}

func TestAProxyThatRefusesIsNotBypassed(t *testing.T) {
	n, guest := startDevice(t, &Upstream{Kind: "socks5", Host: "127.0.0.1", Port: 1}) // nothing listens
	if err := echoTCP(t, guest, "203.0.113.9:443"); err == nil {
		t.Fatal("connected without the proxy")
	}
	if n.stats.Failed.Load() == 0 {
		t.Fatal("not counted")
	}
}
