// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"fmt"
	"net"
	"net/netip"
	"strings"
	"testing"
)

const (
	placeAnswer = `{"ip":"203.0.113.9","city":"Amsterdam","region":"North Holland","country":"NL","loc":"52.3,4.9",
		"org":"AS64500 Example Networks","timezone":"Europe/Amsterdam"}`
	linuxSYN   = `{"ip":"x","tcpip":{"tcp_syn":{"ttl":52,"options":["mss","sackOK","timestamp","nop","wscale"]}}}`
	windowsSYN = `{"details":{},"fp":{"ip_ttl":113,"tcp_options":"M1240,N,W8,N,N,S,","tcp_mss":1240}}`
)

func everySite(t *testing.T, change func(answers map[string]string)) (checkTargets, string) {
	answers := map[string]string{"/cdn-cgi/trace": traceAnswer, "/place": placeAnswer, "/system-1": linuxSYN,
		"/system-2": windowsSYN, "/plain": "198.51.100.7\n", "/page": "<html>hello</html>"}
	change(answers)
	proxy := newFakeProxy(t)
	proxy.behind = relay
	return sites(t, answers), fmt.Sprintf("http://127.0.0.1:%d", proxy.port())
}

// shut is the address of a site nobody reaches through the proxy.
func shut(t *testing.T) string {
	closed, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer closed.Close()
	return "https://" + closed.Addr().String() + "/"
}

func TestCheckTellsWhatSitesSeeOfTheExit(t *testing.T) {
	targets, url := everySite(t, func(map[string]string) {})
	got := checkURL(t, url, targets)
	want := exitFacts{Country: "NL", City: "Amsterdam", TimeZone: "Europe/Amsterdam",
		Network: "AS64500 Example Networks", System: "linux"}
	if got.Location == nil || *got.Location != (exitLocation{52.3, 4.9}) {
		t.Fatalf("no location: %+v", got)
	}
	want.Location = got.Location
	if !got.OK || got.ExitIP != "203.0.113.9" || got.exitFacts != want || got.SeveralExits {
		t.Fatalf("%+v", got)
	}
	// The caller has them already.
	known := checkLine(t, checkRequest{URL: url, Known: "203.0.113.9"}, targets)
	if !known.OK || known.exitFacts != (exitFacts{Country: "NL"}) {
		t.Fatalf("asked again: %+v", known)
	}
	other := checkLine(t, checkRequest{URL: url, Known: "203.0.113.8"}, targets)
	want.Location = other.Location
	if other.Location == nil || other.exitFacts != want {
		t.Fatalf("another address, but not asked: %+v", other)
	}
}

func TestFactsNobodyTellsAreLeftOut(t *testing.T) {
	targets, url := everySite(t, func(answers map[string]string) {
		answers["/place"] = `{"ip":"203.0.113.9","city":"a\u0007b","country":"Netherlands","loc":"here","timezone":"../../etc"}`
		answers["/system-1"] = "busy"
	})
	got := checkURL(t, url, targets)
	if !got.OK || got.exitFacts != (exitFacts{Country: "NL", System: "windows"}) || got.Error != "" {
		t.Fatalf("%+v", got)
	}
	targets.place, targets.system = shut(t), nil
	if got := checkURL(t, url, targets); !got.OK || got.exitFacts != (exitFacts{Country: "NL"}) {
		t.Fatalf("%+v", got)
	}
}

func TestAProxyWithAnotherExitForEveryConnection(t *testing.T) {
	targets, url := everySite(t, func(answers map[string]string) {
		answers["/place"] = strings.Replace(placeAnswer, "203.0.113.9", "203.0.113.77", 1)
	})
	got := checkURL(t, url, targets)
	if !got.SeveralExits || got.ExitIP != "203.0.113.9" || got.City != "" || got.Country != "NL" {
		t.Fatalf("%+v", got)
	}
}

func TestTheServiceOfTheCallerDecides(t *testing.T) {
	targets, url := everySite(t, func(answers map[string]string) { delete(answers, "/place") })
	at := func(path string) string { return strings.Replace(targets.service, "/cdn-cgi/trace", path, 1) }
	ask := func(service string) checkResult {
		return checkLine(t, checkRequest{URL: url, Service: service}, targets)
	}
	if got := ask(at("/plain")); !got.OK || got.ExitIP != "198.51.100.7" || got.LatencyMs == nil {
		t.Fatalf("%+v", got)
	}
	if got := ask(at("/page")); !got.OK || got.ExitIP != "" {
		t.Fatalf("a page without an address: %+v", got)
	}
	// Nobody else is asked in its place, though the fallback of the program answers.
	if got := ask(shut(t)); got.OK || got.Error == "" {
		t.Fatalf("%+v", got)
	}
	if got := ask("http://" + targets.fallback + "/plain"); got.OK || !strings.Contains(got.Error, "https://") {
		t.Fatalf("%+v", got)
	}
}

func TestReadExit(t *testing.T) {
	for body, want := range map[string]string{
		" 198.51.100.7\r\n":                             "198.51.100.7",
		"::ffff:198.51.100.7":                           "198.51.100.7",
		"2001:DB8::1":                                   "2001:db8::1",
		`{"ip":"198.51.100.7","city":"x"}`:              "198.51.100.7",
		`{"origin":"198.51.100.7"}`:                     "198.51.100.7",
		"fl=1\nip=198.51.100.7\nloc=DE\n":               "198.51.100.7 DE",
		"ip=198.51.100.7\nloc=XX":                       "198.51.100.7",
		`{"ip":7}`:                                      "",
		"198.51.100.7, 198.51.100.8":                    "",
		"fe80::1%eth0":                                  "",
		"<html>your address is ip=198.51.100.7 </html>": "",
	} {
		exit, country := readExit(body)
		if got := strings.TrimSpace(exit + " " + country); got != want {
			t.Errorf("%q: %q, not %q", body, got, want)
		}
	}
}

func TestReadLocation(t *testing.T) {
	if got := readLocation("-33.8688,151.2093"); got == nil || *got != (exitLocation{-33.8688, 151.2093}) {
		t.Fatalf("%+v", got)
	}
	for _, text := range []string{"", "52.3", "91,0", "0,181", "NaN,0", "a,b", "1,2,3"} {
		if got := readLocation(text); got != nil {
			t.Errorf("%q: %+v", text, *got)
		}
	}
}

func TestSystemFamilies(t *testing.T) {
	for _, c := range []struct {
		ttl     int
		options string
		family  string
	}{
		{113, "mss,nop,wscale,nop,nop,sackOK", "windows"},
		{120, "mss,nop,wscale,nop,nop,timestamp,sackOK", "windows"},
		{51, "mss,sackOK,timestamp,nop,wscale", "linux"},
		{52, "mss,nop,wscale,nop,nop,timestamp,sackOK,eol", "apple"},
		{64, "mss", ""},
		{64, "", ""},
	} {
		if got := systemFamily(c.ttl, strings.Split(c.options, ",")); got != c.family {
			t.Errorf("%d %s: %q", c.ttl, c.options, got)
		}
	}
	if got := readSystem(windowsSYN); got != "windows" {
		t.Errorf("letters: %q", got)
	}
	if readSystem("{}") != "" || readSystem("no") != "" {
		t.Error("a system out of nothing")
	}
}

func TestAddressesOfADNSAnswer(t *testing.T) {
	question, err := addressQuestion("api.example.com")
	if err != nil || string(question[12:]) != "\x03api\x07example\x03com\x00\x00\x01\x00\x01" {
		t.Fatalf("%q %v", question, err)
	}
	for _, host := range []string{"", "a..b", strings.Repeat("a", 64) + ".com", strings.Repeat("abc.", 70) + "com"} {
		if _, err := addressQuestion(host); err == nil {
			t.Errorf("%q can be asked for", host)
		}
	}
	answer := append([]byte(nil), question...)
	answer[7] = 2
	answer = append(answer, "\xc0\x0c\x00\x05\x00\x01\x00\x00\x00\x3c\x00\x04\x01b\xc0\x10"...) // an alias, then its address
	answer = append(answer, "\xc0\x2d\x00\x01\x00\x01\x00\x00\x00\x3c\x00\x04\xc6\x33\x64\x07"...)
	if got, ok := firstAddress(answer); !ok || got != netip.MustParseAddr("198.51.100.7") {
		t.Fatalf("%v %v", got, ok)
	}
	for size := range len(answer) - 1 { // cut anywhere: no address and no panic
		if _, ok := firstAddress(answer[:size]); ok {
			t.Fatalf("an address in %d bytes", size)
		}
	}
}
