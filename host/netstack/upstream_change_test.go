// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bufio"
	"context"
	"io"
	"net"
	"net/netip"
	"strings"
	"testing"
	"time"

	"gvisor.dev/gvisor/pkg/tcpip"
	"gvisor.dev/gvisor/pkg/tcpip/adapters/gonet"
	"gvisor.dev/gvisor/pkg/tcpip/network/ipv4"
	"gvisor.dev/gvisor/pkg/tcpip/stack"
)

// connectTCP opens a connection of the guest to an address on the internet.
func connectTCP(t *testing.T, guest *stack.Stack, dst string) net.Conn {
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	to := netip.MustParseAddrPort(dst)
	conn, err := gonet.DialContextTCP(ctx, guest, tcpip.FullAddress{NIC: 1, Addr: to.Addr(), Port: to.Port()}, ipv4.ProtocolNumber)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { conn.Close() })
	conn.SetDeadline(time.Now().Add(10 * time.Second))
	return conn
}

// ended: the connection carries nothing more, and not because this test waited long enough.
func ended(t *testing.T, conn net.Conn) {
	_, err := conn.Read(make([]byte, 16))
	if timeout, ok := err.(net.Error); err == nil || (ok && timeout.Timeout()) {
		t.Fatalf("the connection still stands: %v", err)
	}
}

func TestTheFirstProxyComesOverStdin(t *testing.T) {
	stdin := bufio.NewScanner(strings.NewReader("socks5://u:secret@h:1080\n{\"id\":1,\"method\":\"stats\"}\n"))
	upstream, err := firstUpstream("-", stdin)
	if err != nil || upstream.Password != "secret" {
		t.Fatalf("%v, %v", upstream, err)
	}
	if !stdin.Scan() || !strings.Contains(stdin.Text(), "stats") {
		t.Fatal("the next line is not the first request")
	}
	for _, nothing := range []string{"", "\n"} {
		if upstream, err := firstUpstream("-", bufio.NewScanner(strings.NewReader(nothing))); err == nil {
			t.Fatalf("%q: went on with %v", nothing, upstream)
		}
	}
}

func TestAnotherProxyEndsWhatIsOpen(t *testing.T) {
	first, second := newFakeProxy(t), newFakeProxy(t)
	n, guest := startDevice(t, &Upstream{Kind: "socks5", Host: "127.0.0.1", Port: first.port()})
	conn := connectTCP(t, guest, "203.0.113.7:443")
	conn.Write([]byte("hello"))
	if _, err := io.ReadFull(conn, make([]byte, 5)); err != nil {
		t.Fatal(err)
	}
	n.SetUpstream(&Upstream{Kind: "socks5", Host: "127.0.0.1", Port: second.port()})
	ended(t, conn)
	if err := echoTCP(t, guest, "203.0.113.8:443"); err != nil {
		t.Fatal(err)
	}
	second.mu.Lock()
	defer second.mu.Unlock()
	if len(second.asked) != 1 || second.asked[0] != "socks5 203.0.113.8:443" {
		t.Fatalf("the second proxy saw %v", second.asked)
	}
}

// stuckFlow does not close until it is let go.
type stuckFlow struct{ let chan struct{} }

func (s *stuckFlow) Close() error { <-s.let; return nil }

func TestAFlowThatDoesNotCloseHoldsUpNothing(t *testing.T) {
	proxy := newFakeProxy(t)
	before := &Upstream{Kind: "socks5", Host: "127.0.0.1", Port: proxy.port()}
	n, guest := startDevice(t, before)
	conn := connectTCP(t, guest, "203.0.113.7:443")
	conn.Write([]byte("hello"))
	if _, err := io.ReadFull(conn, make([]byte, 5)); err != nil {
		t.Fatal(err)
	}
	let := make(chan struct{})
	defer close(let)
	for range 8 {
		if !n.track(&stuckFlow{let}, before) {
			t.Fatal("not kept")
		}
	}
	answered := make(chan struct{})
	go func() {
		n.SetUpstream(nil)
		close(answered)
	}()
	select {
	case <-answered:
	case <-time.After(5 * time.Second):
		t.Fatal("the change waits for a flow")
	}
	ended(t, conn)
}

func TestAFlowOpenedThroughTheProxyBeforeCarriesNothing(t *testing.T) {
	slow, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer slow.Close()
	asked, answer := make(chan struct{}), make(chan struct{})
	carried := make(chan int, 1)
	go func() { // a SOCKS5 proxy that takes its time to connect
		c, err := slow.Accept()
		if err != nil {
			return
		}
		defer c.Close()
		io.ReadFull(c, make([]byte, 3))
		c.Write([]byte{5, 0})
		io.ReadFull(c, make([]byte, 10))
		close(asked)
		<-answer
		c.Write([]byte{5, 0, 0, 1, 0, 0, 0, 0, 0, 0})
		k, _ := c.Read(make([]byte, 16))
		carried <- k
	}()
	n, guest := startDevice(t, &Upstream{Kind: "socks5", Host: "127.0.0.1", Port: uint16(slow.Addr().(*net.TCPAddr).Port)})
	go func() {
		<-asked
		n.SetUpstream(nil)
		close(answer)
	}()
	conn := connectTCP(t, guest, "203.0.113.7:443")
	conn.Write([]byte("secret"))
	ended(t, conn)
	select {
	case k := <-carried:
		if k != 0 {
			t.Fatalf("%d bytes went through the proxy the device no longer has", k)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("the flow still stands")
	}
}
