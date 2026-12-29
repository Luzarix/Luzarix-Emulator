// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/netip"
	"time"
)

// Public resolvers asked over HTTPS (RFC 8484) through the device's proxy; their certificates name these addresses.
var dohResolvers = []string{"https://1.1.1.1/dns-query", "https://8.8.8.8/dns-query"}

const dnsTimeout = 5 * time.Second

// resolve answers one DNS query message: through the host's DNS servers when the device has no proxy, else over
// HTTPS to a public resolver through the proxy — never past it.
func resolve(ctx context.Context, upstream *Upstream, query []byte) ([]byte, error) {
	if len(query) < 12 {
		return nil, errors.New("short DNS query")
	}
	ctx, cancel := context.WithTimeout(ctx, dnsTimeout)
	defer cancel()
	if upstream == nil {
		return resolveDirect(ctx, query)
	}
	var last error
	for _, url := range dohResolvers {
		answer, err := resolveDoH(ctx, upstream, url, query)
		if err == nil {
			return answer, nil
		}
		last = err
	}
	return nil, last
}

func resolveDoH(ctx context.Context, upstream *Upstream, url string, query []byte) ([]byte, error) {
	client := &http.Client{
		Timeout: dnsTimeout,
		Transport: &http.Transport{
			DialContext: func(ctx context.Context, _, addr string) (net.Conn, error) {
				return upstream.DialTCP(ctx, addr)
			},
			ForceAttemptHTTP2: true,
		},
	}
	defer client.CloseIdleConnections()
	request, err := http.NewRequestWithContext(ctx, http.MethodPost, url, bytes.NewReader(query))
	if err != nil {
		return nil, err
	}
	request.Header.Set("Content-Type", "application/dns-message")
	request.Header.Set("Accept", "application/dns-message")
	response, err := client.Do(request)
	if err != nil {
		return nil, err
	}
	defer response.Body.Close()
	if response.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("%s answered %s", url, response.Status)
	}
	return io.ReadAll(io.LimitReader(response.Body, 65535))
}

// resolveDirect asks the host's DNS servers over UDP, and over TCP when the answer was truncated.
func resolveDirect(ctx context.Context, query []byte) ([]byte, error) {
	var last error = errors.New("no DNS server")
	for _, server := range hostDNSServers() {
		answer, err := exchangeUDP(ctx, server, query)
		if err == nil && len(answer) > 2 && answer[2]&0x02 != 0 { // TC: truncated
			answer, err = exchangeTCP(ctx, server, query)
		}
		if err == nil {
			return answer, nil
		}
		last = err
	}
	return nil, last
}

func exchangeUDP(ctx context.Context, server netip.AddrPort, query []byte) ([]byte, error) {
	conn, err := (&net.Dialer{}).DialContext(ctx, "udp", server.String())
	if err != nil {
		return nil, err
	}
	defer conn.Close()
	deadline, _ := ctx.Deadline()
	_ = conn.SetDeadline(deadline)
	if _, err := conn.Write(query); err != nil {
		return nil, err
	}
	buf := make([]byte, 65535)
	for {
		n, err := conn.Read(buf)
		if err != nil {
			return nil, err
		}
		if n >= 2 && bytes.Equal(buf[:2], query[:2]) {
			return buf[:n], nil
		}
	}
}

func exchangeTCP(ctx context.Context, server netip.AddrPort, query []byte) ([]byte, error) {
	conn, err := (&net.Dialer{}).DialContext(ctx, "tcp", server.String())
	if err != nil {
		return nil, err
	}
	defer conn.Close()
	deadline, _ := ctx.Deadline()
	_ = conn.SetDeadline(deadline)
	if _, err := conn.Write(binary.BigEndian.AppendUint16(nil, uint16(len(query)))); err != nil {
		return nil, err
	}
	if _, err := conn.Write(query); err != nil {
		return nil, err
	}
	return readTCPMessage(conn)
}

// readTCPMessage reads one length-prefixed DNS message (RFC 1035 4.2.2).
func readTCPMessage(r io.Reader) ([]byte, error) {
	size := make([]byte, 2)
	if _, err := io.ReadFull(r, size); err != nil {
		return nil, err
	}
	message := make([]byte, binary.BigEndian.Uint16(size))
	if _, err := io.ReadFull(r, message); err != nil {
		return nil, err
	}
	return message, nil
}

// servfail is the answer when no resolver could be reached: the query with QR, RA and RCODE 2 set.
func servfail(query []byte) []byte {
	if len(query) < 12 {
		return nil
	}
	answer := append([]byte(nil), query...)
	answer[2] |= 0x80
	answer[3] = answer[3]&0xf0 | 0x80 | 2
	return answer
}
