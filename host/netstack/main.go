// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

// luz-net: the network of one device on Luzarix Emulator (ADR 0024).
//
// crosvm's slirp process relays the device's virtio-net frames to this program's named pipe (crosvm patch 0014,
// LUZ_NET_PIPE). The frames end in a userspace TCP/IP stack (gVisor): DHCP, ARP and DNS are answered here, every TCP
// connection and UDP flow is opened again by the host — directly, or through the device's upstream proxy (HTTP
// CONNECT, SOCKS4, SOCKS5 with UDP ASSOCIATE), with nothing sent around the proxy.
//
//	luz-net --pipe \\.\pipe\luzarix-net-<device> [--proxy socks5://user:password@host:port | --proxy -]
//
// `--proxy -`: the first line of stdin is the proxy. A command line can be read by every program of the user, and the
// proxy has a password.
//
// Control on stdin / stdout, one JSON object per line: {"id":1,"method":"proxy","params":{"url":"…"}} (an empty url:
// direct), {"id":2,"method":"stats"}; answers {"id":…,"result":…} or {"id":…,"error":"…"}. The first line out is
// {"event":"ready","pipe":…}. The program ends when its stdin closes (the runtime went away).
//
//	luz-net check
//
// tells whether a device would reach the internet through a proxy (check.go): {"url":"…"} on stdin, one line of JSON
// on stdout.
package main

import (
	"bufio"
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"log"
	"os"
	"sync"
)

func sprintf(format string, args ...any) string { return fmt.Sprintf(format, args...) }

type request struct {
	ID     any             `json:"id"`
	Method string          `json:"method"`
	Params json.RawMessage `json:"params"`
}

func main() {
	if len(os.Args) == 2 && os.Args[1] == "check" {
		os.Exit(runCheck(os.Stdin, os.Stdout, os.Stderr, publicTargets()))
	}
	pipe := flag.String("pipe", "", `the named pipe crosvm relays frames to, \\.\pipe\luzarix-net-<device>`)
	proxy := flag.String("proxy", "", "upstream proxy: http://, socks4:// or socks5://[user:password@]host:port; -: the first line of stdin")
	flag.Parse()
	log.SetFlags(log.Ltime | log.Lmicroseconds)
	log.SetOutput(os.Stderr)
	if *pipe == "" {
		log.Fatal("--pipe is required")
	}
	scanner := bufio.NewScanner(os.Stdin)
	scanner.Buffer(make([]byte, 64*1024), 1<<20)
	upstream, err := firstUpstream(*proxy, scanner)
	if err != nil {
		log.Fatal(err)
	}
	n, err := NewNetstack(upstream)
	if err != nil {
		log.Fatal(err)
	}
	listener, err := listenPipe(*pipe)
	if err != nil {
		log.Fatalf("pipe %s: %v", *pipe, err)
	}
	out := json.NewEncoder(os.Stdout)
	var outMu sync.Mutex
	send := func(v any) {
		outMu.Lock()
		defer outMu.Unlock()
		_ = out.Encode(v)
	}
	queue := newLogQueue(os.Stderr) // from here on: log.Fatal above ends the program and is written at once
	log.SetOutput(queue)
	defer queue.End()
	send(map[string]any{"event": "ready", "pipe": *pipe})
	log.Printf("luz-net on %s, upstream %s", *pipe, upstream)

	go func() {
		for {
			conn, err := listener.Accept()
			if err != nil {
				log.Printf("pipe accept: %v", err)
				return
			}
			log.Printf("frames connected")
			err = n.serveLink(context.Background(), conn)
			conn.Close()
			log.Printf("frames disconnected: %v", err)
		}
	}()

	for scanner.Scan() {
		var req request
		if err := json.Unmarshal(scanner.Bytes(), &req); err != nil {
			send(map[string]any{"error": "not JSON: " + err.Error()})
			continue
		}
		result, err := n.control(req)
		if err != nil {
			send(map[string]any{"id": req.ID, "error": err.Error()})
		} else {
			send(map[string]any{"id": req.ID, "result": result})
		}
	}
	listener.Close()
}

// firstUpstream reads the proxy the device starts with. `-` that names none is an error, never a direct connection.
func firstUpstream(proxy string, stdin *bufio.Scanner) (*Upstream, error) {
	if proxy != "-" {
		return ParseUpstream(proxy)
	}
	if !stdin.Scan() || stdin.Text() == "" {
		return nil, errorf("--proxy -: stdin names no proxy")
	}
	return ParseUpstream(stdin.Text())
}

func (n *Netstack) control(req request) (any, error) {
	switch req.Method {
	case "proxy":
		var params struct {
			URL string `json:"url"`
		}
		if len(req.Params) > 0 {
			if err := json.Unmarshal(req.Params, &params); err != nil {
				return nil, err
			}
		}
		upstream, err := ParseUpstream(params.URL)
		if err != nil {
			return nil, err
		}
		n.SetUpstream(upstream)
		return map[string]any{"upstream": upstream.String()}, nil
	case "stats":
		return map[string]any{
			"rx_bytes":        n.stats.RxBytes.Load(),
			"tx_bytes":        n.stats.TxBytes.Load(),
			"tcp_connections": n.stats.TCPConnections.Load(),
			"udp_flows":       n.stats.UDPFlows.Load(),
			"dns_queries":     n.stats.DNSQueries.Load(),
			"dropped":         n.stats.Dropped.Load(),
			"failed":          n.stats.Failed.Load(),
			"upstream":        n.upstream.Load().String(),
		}, nil
	default:
		return nil, fmt.Errorf("unknown method %q", req.Method)
	}
}
