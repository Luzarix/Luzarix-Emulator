// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"crypto/x509"
	"encoding/json"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"strings"
	"testing"
	"time"
)

const traceAnswer = "fl=1\nh=1.1.1.1\nip=203.0.113.9\nts=1\nloc=NL\nwarp=off\n"

// site: a TLS server in the place of a public address; targets that name it, and a second one, as the fallback.
func site(t *testing.T, body string) checkTargets {
	return sites(t, map[string]string{"/cdn-cgi/trace": body})
}

// sites is `site` with an answer for each path; the check asks for the place and the system when they have one.
func sites(t *testing.T, answers map[string]string) checkTargets {
	server := httptest.NewUnstartedServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		body, known := answers[r.URL.Path]
		if !known || r.UserAgent() != "" {
			http.NotFound(w, r)
			return
		}
		io.WriteString(w, body)
	}))
	server.Config.ErrorLog = log.New(io.Discard, "", 0)
	server.StartTLS()
	t.Cleanup(server.Close)
	roots := x509.NewCertPool()
	roots.AddCert(server.Certificate())
	address := server.Listener.Addr().String()
	targets := checkTargets{service: "https://" + address + "/cdn-cgi/trace", fallback: address,
		dns: netip.MustParseAddrPort("192.0.2.53:53"), roots: roots}
	if _, known := answers["/place"]; known {
		targets.place = "https://" + address + "/place"
	}
	for _, path := range []string{"/system-1", "/system-2"} {
		if _, known := answers[path]; known {
			targets.system = append(targets.system, "https://"+address+path)
		}
	}
	return targets
}

// relay connects the client of the proxy with the address it asked for.
func relay(dst string, c net.Conn) {
	to, err := net.Dial("tcp", dst)
	if err != nil {
		return
	}
	defer to.Close()
	go io.Copy(to, c)
	io.Copy(c, to)
}

func checkURL(t *testing.T, url string, targets checkTargets) checkResult {
	t.Helper()
	return checkLine(t, checkRequest{URL: url}, targets)
}

func checkLine(t *testing.T, request checkRequest, targets checkTargets) checkResult {
	t.Helper()
	line, _ := json.Marshal(request)
	var out, messages bytes.Buffer
	if code := runCheck(bytes.NewReader(append(line, '\n')), &out, &messages, targets); code != 0 {
		t.Fatalf("exit code %d: %s", code, &messages)
	}
	if strings.Count(out.String(), "\n") != 1 || strings.Contains(out.String(), "secret") {
		t.Fatalf("not one line, or the password in it: %s", &out)
	}
	var result checkResult
	if err := json.Unmarshal(out.Bytes(), &result); err != nil {
		t.Fatal(err)
	}
	return result
}

func TestCheckLearnsTheExitThroughEachKind(t *testing.T) {
	targets := site(t, traceAnswer)
	proxy := newFakeProxy(t)
	proxy.behind = relay
	proxy.resolves.Store(true)
	for _, kind := range []string{"http", "socks4", "socks5"} {
		got := checkURL(t, fmt.Sprintf("%s://127.0.0.1:%d", kind, proxy.port()), targets)
		if !got.OK || got.ExitIP != "203.0.113.9" || got.Country != "NL" || got.LatencyMs == nil || got.Error != "" {
			t.Fatalf("%s: %+v", kind, got)
		}
		if got.UDP != (kind == "socks5") {
			t.Fatalf("%s: UDP %v", kind, got.UDP)
		}
	}
	proxy.mu.Lock()
	defer proxy.mu.Unlock()
	want := []string{"http " + targets.fallback, "socks4 " + targets.fallback, "socks5 " + targets.fallback, "socks5-udp",
		"udp-datagram 192.0.2.53:53"}
	if strings.Join(proxy.asked, ",") != strings.Join(want, ",") {
		t.Fatalf("the proxy saw %v", proxy.asked)
	}
}

func TestAnAnswerWithoutAnExitAddressIsEnough(t *testing.T) {
	targets := site(t, "ip=nonsense\nloc=XX\n")
	proxy := newFakeProxy(t)
	proxy.behind = relay
	got := checkURL(t, fmt.Sprintf("http://127.0.0.1:%d", proxy.port()), targets)
	if !got.OK || got.ExitIP != "" || got.Country != "" {
		t.Fatalf("%+v", got)
	}
}

func TestTheSecondAddressDecidesWhenTheFirstIsShut(t *testing.T) {
	targets := site(t, traceAnswer)
	reachable := targets.fallback
	targets.service = "https://192.0.2.1/cdn-cgi/trace"
	proxy := newFakeProxy(t)
	proxy.behind = func(dst string, c net.Conn) {
		if dst == reachable {
			relay(dst, c)
		}
	}
	url := fmt.Sprintf("http://127.0.0.1:%d", proxy.port())
	if got := checkURL(t, url, targets); !got.OK || got.LatencyMs == nil || got.ExitIP != "" {
		t.Fatalf("%+v", got)
	}
	targets.fallback = "192.0.2.2:443"
	if got := checkURL(t, url, targets); got.OK || got.LatencyMs != nil || got.Error == "" {
		t.Fatalf("both are shut: %+v", got)
	}
}

func TestACertificateOfTheProxyIsNotAccepted(t *testing.T) {
	targets := site(t, traceAnswer)
	targets.roots = x509.NewCertPool()
	proxy := newFakeProxy(t)
	proxy.behind = relay
	got := checkURL(t, fmt.Sprintf("http://127.0.0.1:%d", proxy.port()), targets)
	if got.OK || !strings.Contains(got.Error, "certificates") {
		t.Fatalf("%+v", got)
	}
}

// answering: a server that says the same thing to everybody who connected and wrote something, then waits.
func answering(t *testing.T, answer string) uint16 {
	l, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { l.Close() })
	go func() {
		for {
			c, err := l.Accept()
			if err != nil {
				return
			}
			go func() {
				defer c.Close()
				if _, err := c.Read(make([]byte, 4096)); err != nil {
					return
				}
				for _, part := range strings.SplitAfter(answer, "|") {
					io.WriteString(c, strings.TrimSuffix(part, "|"))
					if strings.HasSuffix(part, "|") {
						c.Read(make([]byte, 4096))
					}
				}
			}()
		}
	}()
	return uint16(l.Addr().(*net.TCPAddr).Port)
}

func TestReasonsInPlainWords(t *testing.T) {
	targets := site(t, traceAnswer)
	closed, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	nobody := closed.Addr().String()
	closed.Close()
	at := func(kind, login, answer string) string {
		return fmt.Sprintf("%s://%s127.0.0.1:%d", kind, login, answering(t, answer))
	}
	for name, c := range map[string]struct{ url, words string }{
		"nobody listens":    {"socks5://user:secret@" + nobody, "connection refused"},
		"http 407":          {at("http", "user:secret@", "HTTP/1.1 407 secret\r\n\r\n"), "refused the user name"},
		"http 407 no login": {at("http", "", "HTTP/1.1 407 no\r\n\r\n"), "asks for a user name"},
		"http 403":          {at("http", "user:secret@", "HTTP/1.1 403 secret\r\n\r\n"), "HTTP 403 Forbidden"},
		"socks5 password":   {at("socks5", "user:secret@", "\x05\x02|\x01\x01"), "refused the user name"},
		"socks5 needs one":  {at("socks5", "", "\x05\xff"), "asks for a user name"},
		"socks5 rules":      {at("socks5", "", "\x05\x00|\x05\x02\x00\x01\x00\x00\x00\x00\x00\x00"), "not allowed by its rules"},
		"socks4 refuses":    {at("socks4", "", "\x00\x5b\x00\x00\x00\x00\x00\x00"), "SOCKS4 code 0x5b"},
		"http is no socks5": {at("socks5", "", "HTTP/1.1 400 Bad Request\r\n\r\n"), "not one of this kind"},
		"closes at once":    {at("http", "", ""), "closed the connection"},
		"no address":        {"ftp://user:secret@h:1", "no proxy address"},
		"broken escape":     {"http://user:se%zzcret@h:1", "no proxy address"},
	} {
		if got := checkURL(t, c.url, targets); got.OK || !strings.Contains(got.Error, c.words) {
			t.Errorf("%s: %+v", name, got)
		}
	}
}

func TestAHostNameNobodyKnows(t *testing.T) {
	u := &Upstream{Kind: "http", Host: "proxy.example", Port: 80}
	for _, c := range []struct {
		err   net.DNSError
		words string
	}{{net.DNSError{IsNotFound: true}, "is not known"}, {net.DNSError{IsTimeout: true}, "could not be looked up"}} {
		if got := u.dialReason(&net.OpError{Op: "dial", Err: &c.err}); !strings.Contains(got, "proxy.example "+c.words) {
			t.Fatal(got)
		}
	}
}

func TestASilentProxyDoesNotHoldTheCheck(t *testing.T) {
	if testing.Short() {
		t.Skip("takes the time of a step")
	}
	l, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer l.Close()
	begin := time.Now()
	got := checkURL(t, "http://"+l.Addr().String(), site(t, traceAnswer))
	if got.OK || !strings.Contains(got.Error, "nothing comes through") || time.Since(begin) > checkTotal+time.Second {
		t.Fatalf("%v: %+v", time.Since(begin), got)
	}
}

func TestInputThatIsNoRequest(t *testing.T) {
	for _, line := range []string{"", "\n", "socks5://user:secret@h:1\n", "{}\n"} {
		var out, messages bytes.Buffer
		code := runCheck(strings.NewReader(line), &out, &messages, publicTargets())
		if code != 2 || out.Len() != 0 || strings.Contains(messages.String(), "secret") {
			t.Fatalf("%q: %d %s %s", line, code, &out, &messages)
		}
	}
}
