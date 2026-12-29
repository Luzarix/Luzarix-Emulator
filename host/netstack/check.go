// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bufio"
	"context"
	"crypto/x509"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/netip"
	"strings"
	"sync"
	"time"
)

// `luz-net check` (ADR 0049) tells whether a device would reach the internet through a proxy, and what sites see of its
// exit (ADR 0052): one JSON line with its URL comes in, one with the result goes out. It uses the connections a device's
// network uses.

const (
	checkStep  = 8 * time.Second
	checkTotal = 20 * time.Second
	// UDP loses packets: the question is asked again and again. Many proxies accept UDP and carry none; waiting
	// longer for them would only make a check long.
	checkUDPStep  = 4 * time.Second
	checkUDPAgain = time.Second
	checkInput    = 64 * 1024
)

// checkTargets are the addresses a check reaches through the proxy.
type checkTargets struct {
	service  string // tells the exit address; the caller can name another one
	fallback string // decides when that of the program cannot be reached through the proxy
	dns      netip.AddrPort
	place    string         // tells where the exit is; empty: not asked
	system   []string       // show a caller its own TCP handshake; asked in this order until one tells
	roots    *x509.CertPool // nil: those of the computer
}

func publicTargets() checkTargets {
	return checkTargets{
		service:  "https://1.1.1.1/cdn-cgi/trace",
		fallback: "8.8.8.8:443",
		dns:      netip.MustParseAddrPort("1.1.1.1:53"),
		place:    "https://ipinfo.io/json",
		system:   []string{"https://tls.peet.ws/api/all", "https://tcpip.incolumitas.com/classify?detail=1"},
	}
}

// checkRequest is the line that comes in.
type checkRequest struct {
	URL string `json:"url"`
	// Service is an https address that answers with the address of its caller; empty: the program's.
	Service string `json:"service"`
	// Known is an exit address whose place and system the caller has: they are not asked for again.
	Known string `json:"known"`
}

type checkResult struct {
	OK        bool   `json:"ok"`
	LatencyMs *int64 `json:"latency_ms,omitempty"`
	ExitIP    string `json:"exit_ip,omitempty"`
	exitFacts
	UDP bool `json:"udp"`
	// SeveralExits: two connections of this check left from different addresses.
	SeveralExits bool   `json:"several_exits,omitempty"`
	Error        string `json:"error,omitempty"`
}

// runCheck answers one line of input; the exit code is 0 when it could, whatever the proxy does.
func runCheck(in io.Reader, out, messages io.Writer, targets checkTargets) int {
	line, err := bufio.NewReader(io.LimitReader(in, checkInput)).ReadBytes('\n')
	if err != nil && !errors.Is(err, io.EOF) {
		fmt.Fprintf(messages, "check: %v\n", err)
		return 1
	}
	var request checkRequest
	if json.Unmarshal(line, &request) != nil || strings.TrimSpace(request.URL) == "" {
		fmt.Fprintln(messages, `check: one line {"url":"socks5://…"} is expected on the standard input`)
		return 2
	}
	result := checkResult{Error: "this is no proxy address: it needs http://, socks4:// or socks5://, a host and a port"}
	if upstream, err := ParseUpstream(request.URL); err == nil && upstream != nil {
		if request.Service != "" {
			targets.service, targets.fallback = request.Service, ""
		}
		ctx, cancel := context.WithTimeout(context.Background(), checkTotal)
		defer cancel()
		result = upstream.check(ctx, targets, request.Known)
	}
	if err := json.NewEncoder(out).Encode(result); err != nil {
		return 1
	}
	return 0
}

// check goes through the steps of ADR 0049 and 0052. Nothing in it connects past the proxy.
func (u *Upstream) check(ctx context.Context, targets checkTargets, known string) checkResult {
	result, final := u.checkExit(ctx, targets)
	if !result.OK && !final && targets.fallback != "" {
		if latency, err := u.reaches(ctx, targets.fallback, targets.roots); err == nil {
			result = checkResult{OK: true, LatencyMs: &latency}
		}
	}
	if !result.OK {
		return result
	}
	var steps sync.WaitGroup
	var place exitPlace
	var system string
	steps.Go(func() { result.UDP = u.checkUDP(ctx, targets.dns) })
	if result.ExitIP == "" || result.ExitIP != known {
		steps.Go(func() { place = u.checkPlace(ctx, targets) })
		steps.Go(func() { system = u.checkSystem(ctx, targets) })
	}
	steps.Wait()
	result.add(place)
	result.System = system
	return result
}

// checkExit asks the service for the exit address. `final`: another address would not do better, the proxy itself is
// the reason.
func (u *Upstream) checkExit(ctx context.Context, targets checkTargets) (result checkResult, final bool) {
	body, latency, err := u.ask(ctx, targets.service, targets.roots)
	if err != nil {
		var refused *refusedTarget
		var unreachable *unreachableProxy
		if errors.As(err, &unreachable) {
			return checkResult{Error: u.dialReason(unreachable.err)}, true
		}
		return checkResult{Error: tunnelReason(err)}, latency == nil && !errors.As(err, &refused) && !timedOut(err)
	}
	// An answer without an address is still an answer: the proxy works.
	exit, country := readExit(body)
	return checkResult{OK: true, LatencyMs: latency, ExitIP: exit, exitFacts: exitFacts{Country: country}}, true
}

// checkUDP asks one DNS question over UDP through a proxy that can carry it.
func (u *Upstream) checkUDP(ctx context.Context, server netip.AddrPort) bool {
	if !u.CarriesUDP() {
		return false
	}
	ctx, cancel := context.WithTimeout(ctx, checkUDPStep)
	defer cancel()
	flow, err := u.DialUDP(ctx, server)
	if err != nil {
		return false
	}
	defer flow.Close()
	// "example.com IN A", recursion wanted.
	question := []byte{0x4c, 0x5a, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 7, 'e', 'x', 'a', 'm', 'p', 'l', 'e', 3, 'c', 'o', 'm',
		0, 0, 1, 0, 1}
	answered := make(chan bool, 1)
	go func() {
		answer := make([]byte, 65535)
		for {
			n, err := flow.Read(answer)
			if err != nil {
				answered <- false
				return
			}
			if n >= 12 && answer[0] == question[0] && answer[1] == question[1] && answer[2]&0x80 != 0 {
				answered <- true
				return
			}
		}
	}()
	again := time.NewTicker(checkUDPAgain)
	defer again.Stop()
	for {
		if flow.Write(question) != nil {
			return false
		}
		select {
		case ok := <-answered:
			return ok
		case <-ctx.Done():
			return false
		case <-again.C:
		}
	}
}
