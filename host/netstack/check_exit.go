// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"crypto/tls"
	"crypto/x509"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/netip"
	"strings"
	"sync/atomic"
	"time"
)

// maxAnswer is enough for every service a check asks.
const maxAnswer = 64 * 1024

// ask gets an https address through the proxy, its name looked up through the proxy too. The latency is the time until
// the connection was open, also when no answer came through it. A page that says no is an answer without a body.
func (u *Upstream) ask(ctx context.Context, address string, roots *x509.CertPool) (body string, latency *int64, err error) {
	var opened atomic.Pointer[int64]
	defer func() { latency = opened.Load() }()
	client := http.Client{
		Timeout: 2 * checkStep,
		Transport: &http.Transport{
			DisableKeepAlives:   true,
			TLSClientConfig:     &tls.Config{RootCAs: roots, MinVersion: tls.VersionTLS12},
			TLSHandshakeTimeout: checkStep,
			DialContext: func(ctx context.Context, _, dst string) (net.Conn, error) {
				dst, err := u.lookUp(ctx, dst)
				if err != nil {
					return nil, err
				}
				conn, took, err := u.open(ctx, dst)
				if err == nil {
					opened.CompareAndSwap(nil, &took)
				}
				return conn, err
			},
		},
		CheckRedirect: func(next *http.Request, _ []*http.Request) error {
			if next.URL.Scheme != "https" {
				return errors.New("the service sends its callers to an address that is not https")
			}
			return nil
		},
	}
	request, err := http.NewRequestWithContext(ctx, http.MethodGet, address, nil)
	if err != nil || request.URL.Scheme != "https" {
		return "", nil, errors.New("the service that tells the exit address needs an https:// address")
	}
	// None is sent: no site learns from a check whose exit this is.
	request.Header.Set("User-Agent", "")
	response, err := client.Do(request)
	if err != nil {
		return "", nil, err
	}
	defer response.Body.Close()
	bytes, err := io.ReadAll(io.LimitReader(response.Body, maxAnswer))
	if err != nil || response.StatusCode != http.StatusOK {
		return "", nil, nil
	}
	return string(bytes), nil, nil
}

// lookUp gives `host:port` the IPv4 address of its host, asked for as a device behind the proxy would.
func (u *Upstream) lookUp(ctx context.Context, dst string) (string, error) {
	host, port, err := net.SplitHostPort(dst)
	if err != nil {
		return "", err
	}
	if _, err := netip.ParseAddr(host); err == nil {
		return dst, nil
	}
	question, err := addressQuestion(host)
	if err != nil {
		return "", err
	}
	answer, err := resolve(ctx, u, question)
	if err != nil {
		return "", err
	}
	address, ok := firstAddress(answer)
	if !ok {
		return "", errNoSuchName
	}
	return net.JoinHostPort(address.String(), port), nil
}

// addressQuestion is the DNS message that asks for the IPv4 addresses of a host.
func addressQuestion(host string) ([]byte, error) {
	message := []byte{0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0} // RFC 8484 wants the id 0
	for _, label := range strings.Split(strings.TrimSuffix(host, "."), ".") {
		if label == "" || len(label) > 63 {
			return nil, errNoSuchName
		}
		message = append(append(message, byte(len(label))), label...)
	}
	if len(message) > 12+254 {
		return nil, errNoSuchName
	}
	return append(message, 0, 0, 1, 0, 1), nil
}

// firstAddress takes the first IPv4 address out of a DNS answer.
func firstAddress(answer []byte) (netip.Addr, bool) {
	if len(answer) < 12 {
		return netip.Addr{}, false
	}
	at := 12
	for range int(answer[4])<<8 | int(answer[5]) {
		at = pastName(answer, at) + 4
	}
	for range int(answer[6])<<8 | int(answer[7]) {
		at = pastName(answer, at)
		if at+10 > len(answer) {
			break
		}
		kind, size := int(answer[at])<<8|int(answer[at+1]), int(answer[at+8])<<8|int(answer[at+9])
		at += 10
		if at+size > len(answer) {
			break
		}
		if kind == 1 && size == 4 {
			return netip.AddrFrom4([4]byte(answer[at : at+4])), true
		}
		at += size
	}
	return netip.Addr{}, false
}

// pastName is where the name that begins at `at` has ended; the end of the message when it is broken.
func pastName(message []byte, at int) int {
	for at < len(message) {
		size := int(message[at])
		switch {
		case size == 0:
			return at + 1
		case size >= 0xc0: // the rest stands elsewhere
			return at + 2
		}
		at += 1 + size
	}
	return len(message)
}

// readExit finds the caller's address in what a service answered: the address alone, the lines of Cloudflare's trace
// (with its country), or an object with the address under a usual name.
func readExit(body string) (exit, country string) {
	if exit := exitAddress(body); exit != "" {
		return exit, ""
	}
	var object map[string]any
	if json.Unmarshal([]byte(body), &object) == nil {
		for _, name := range []string{"ip", "query", "origin", "ip_addr", "address"} {
			if text, ok := object[name].(string); ok && exitAddress(text) != "" {
				return exitAddress(text), ""
			}
		}
		return "", ""
	}
	for _, line := range strings.Split(body, "\n") {
		key, value, _ := strings.Cut(strings.TrimSpace(line), "=")
		switch key {
		case "ip":
			exit = exitAddress(value)
		case "loc":
			country = countryCode(value)
		}
	}
	return exit, country
}

// exitAddress is the address in the form the service keeps, or nothing.
func exitAddress(text string) string {
	address, err := netip.ParseAddr(strings.TrimSpace(text))
	if err != nil || address.Zone() != "" {
		return ""
	}
	return address.Unmap().String()
}

// countryCode is an ISO 3166-1 alpha-2 code, or nothing (XX: unknown).
func countryCode(text string) string {
	if len(text) != 2 || text == "XX" || strings.Trim(text, "ABCDEFGHIJKLMNOPQRSTUVWXYZ") != "" {
		return ""
	}
	return text
}

// unreachableProxy: no connection to the proxy itself.
type unreachableProxy struct{ err error }

func (e *unreachableProxy) Error() string { return e.err.Error() }

// open makes one connection through the proxy, and says how many milliseconds it took.
func (u *Upstream) open(ctx context.Context, dst string) (net.Conn, int64, error) {
	ctx, cancel := context.WithTimeout(ctx, checkStep)
	defer cancel()
	begin := time.Now()
	conn, err := u.dial(ctx)
	if err != nil {
		return nil, 0, &unreachableProxy{err}
	}
	if err := u.connect(ctx, conn, dst); err != nil {
		conn.Close()
		return nil, 0, err
	}
	return conn, time.Since(begin).Milliseconds(), nil
}

// reaches: whether a TLS site answers through the proxy.
func (u *Upstream) reaches(ctx context.Context, dst string, roots *x509.CertPool) (int64, error) {
	conn, latency, err := u.open(ctx, dst)
	if err != nil {
		return 0, err
	}
	defer conn.Close()
	ctx, cancel := context.WithTimeout(ctx, checkStep)
	defer cancel()
	host, _, err := net.SplitHostPort(dst)
	if err != nil {
		return 0, fmt.Errorf("%s: %w", dst, err)
	}
	secure := tls.Client(conn, &tls.Config{ServerName: host, RootCAs: roots, MinVersion: tls.VersionTLS12})
	return latency, secure.HandshakeContext(ctx)
}
