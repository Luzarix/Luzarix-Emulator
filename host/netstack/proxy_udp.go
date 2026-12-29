// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"encoding/binary"
	"fmt"
	"io"
	"net"
	"net/netip"
	"sync"
	"time"
)

// UDPFlow carries the datagrams of one guest flow to one destination.
type UDPFlow interface {
	Write(b []byte) error
	Read(b []byte) (int, error)
	Close() error
}

// DialUDP opens a UDP flow to dst: directly, or through a SOCKS5 UDP association. Other upstreams cannot carry UDP.
func (u *Upstream) DialUDP(ctx context.Context, dst netip.AddrPort) (UDPFlow, error) {
	if u == nil {
		conn, err := net.DialUDP("udp", nil, net.UDPAddrFromAddrPort(dst))
		if err != nil {
			return nil, err
		}
		return &directUDP{conn}, nil
	}
	if u.Kind != "socks5" {
		return nil, fmt.Errorf("proxy %s cannot carry UDP", u)
	}
	control, err := u.dial(ctx)
	if err != nil {
		return nil, fmt.Errorf("proxy %s: %w", u, err)
	}
	_ = control.SetDeadline(time.Now().Add(dialTimeout))
	if err := u.socks5Handshake(control); err != nil {
		control.Close()
		return nil, err
	}
	relay, err := socks5Request(control, 3, "0.0.0.0:0")
	if err != nil {
		control.Close()
		return nil, err
	}
	_ = control.SetDeadline(time.Time{})
	if !relay.Addr().IsValid() || relay.Addr().IsUnspecified() {
		// The relay is on the proxy's own address.
		host := control.RemoteAddr().(*net.TCPAddr).AddrPort().Addr()
		relay = netip.AddrPortFrom(host, relay.Port())
	}
	conn, err := net.DialUDP("udp", nil, net.UDPAddrFromAddrPort(relay))
	if err != nil {
		control.Close()
		return nil, err
	}
	flow := &socks5UDP{control: control, conn: conn, dst: dst}
	// The association lives as long as its TCP connection.
	go func() {
		_, _ = io.Copy(io.Discard, control)
		flow.Close()
	}()
	return flow, nil
}

type directUDP struct{ c *net.UDPConn }

func (d *directUDP) Write(b []byte) error       { _, err := d.c.Write(b); return err }
func (d *directUDP) Read(b []byte) (int, error) { return d.c.Read(b) }
func (d *directUDP) Close() error               { return d.c.Close() }

type socks5UDP struct {
	control net.Conn
	conn    *net.UDPConn
	dst     netip.AddrPort
	once    sync.Once
}

func (s *socks5UDP) Write(b []byte) error {
	ip := s.dst.Addr().As4()
	packet := []byte{0, 0, 0, 1}
	packet = append(packet, ip[:]...)
	packet = binary.BigEndian.AppendUint16(packet, s.dst.Port())
	_, err := s.conn.Write(append(packet, b...))
	return err
}

func (s *socks5UDP) Read(b []byte) (int, error) {
	buf := make([]byte, 65535)
	for {
		n, err := s.conn.Read(buf)
		if err != nil {
			return 0, err
		}
		// RSV(2) FRAG(1) ATYP(1) ADDR PORT(2) DATA; fragments are not supported (dropped).
		if n < 10 || buf[2] != 0 {
			continue
		}
		offset := 0
		switch buf[3] {
		case 1:
			offset = 10
		case 4:
			offset = 22
		case 3:
			offset = 7 + int(buf[4])
		default:
			continue
		}
		if offset > n {
			continue
		}
		return copy(b, buf[offset:n]), nil
	}
}

func (s *socks5UDP) Close() error {
	s.once.Do(func() {
		s.conn.Close()
		s.control.Close()
	})
	return nil
}
