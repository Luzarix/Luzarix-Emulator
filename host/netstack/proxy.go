// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bufio"
	"context"
	"encoding/base64"
	"encoding/binary"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/netip"
	"net/url"
	"strconv"
	"strings"
	"time"
)

// Upstream is the device's proxy; nil means direct connections through the host.
type Upstream struct {
	Kind     string // "http", "socks4", "socks5"
	Host     string
	Port     uint16
	Username string
	Password string
}

const dialTimeout = 15 * time.Second

// ParseUpstream reads `http://`, `socks4://` or `socks5://[user:password@]host:port` (luz-config's form).
func ParseUpstream(raw string) (*Upstream, error) {
	if strings.TrimSpace(raw) == "" {
		return nil, nil
	}
	u, err := url.Parse(raw)
	if err != nil {
		return nil, fmt.Errorf("proxy %q: %v", redact(raw), err)
	}
	kind := strings.ToLower(u.Scheme)
	if kind != "http" && kind != "socks4" && kind != "socks5" {
		return nil, fmt.Errorf("proxy kind %q is not http, socks4 or socks5", kind)
	}
	port, err := strconv.ParseUint(u.Port(), 10, 16)
	if err != nil || port == 0 || u.Hostname() == "" {
		return nil, fmt.Errorf("proxy %q needs host:port", redact(raw))
	}
	up := &Upstream{Kind: kind, Host: u.Hostname(), Port: uint16(port)}
	if u.User != nil {
		up.Username = u.User.Username()
		up.Password, _ = u.User.Password()
	}
	return up, nil
}

// redact hides a password in a proxy URL for messages.
func redact(raw string) string {
	if u, err := url.Parse(raw); err == nil && u.User != nil {
		u.User = url.User(u.User.Username())
		return u.String()
	}
	return raw
}

func (u *Upstream) address() string { return net.JoinHostPort(u.Host, strconv.Itoa(int(u.Port))) }

// String names the upstream without its password.
func (u *Upstream) String() string {
	if u == nil {
		return "direct"
	}
	return fmt.Sprintf("%s://%s", u.Kind, u.address())
}

// CarriesUDP: whether UDP of the device can go through this upstream (direct, or SOCKS5 UDP ASSOCIATE).
func (u *Upstream) CarriesUDP() bool { return u == nil || u.Kind == "socks5" }

// DialTCP opens a TCP connection to dst, through the upstream when there is one.
func (u *Upstream) DialTCP(ctx context.Context, dst string) (net.Conn, error) {
	if u == nil {
		return (&net.Dialer{Timeout: dialTimeout}).DialContext(ctx, "tcp", dst)
	}
	conn, err := u.dial(ctx)
	if err != nil {
		return nil, fmt.Errorf("proxy %s: %w", u, &unreachableProxy{err})
	}
	if err := u.connect(ctx, conn, dst); err != nil {
		conn.Close()
		return nil, fmt.Errorf("proxy %s to %s: %w", u, dst, err)
	}
	return conn, nil
}

// dial opens a TCP connection to the proxy itself.
func (u *Upstream) dial(ctx context.Context) (net.Conn, error) {
	return (&net.Dialer{Timeout: dialTimeout}).DialContext(ctx, "tcp", u.address())
}

// connect asks the proxy at the other end of conn for a connection to dst; afterwards conn carries it.
func (u *Upstream) connect(ctx context.Context, conn net.Conn, dst string) error {
	deadline, ok := ctx.Deadline()
	if !ok {
		deadline = time.Now().Add(dialTimeout)
	}
	_ = conn.SetDeadline(deadline)
	var err error
	switch u.Kind {
	case "http":
		err = u.httpConnect(conn, dst)
	case "socks4":
		err = u.socks4Connect(conn, dst)
	default:
		err = u.socks5Handshake(conn)
		if err == nil {
			_, err = socks5Request(conn, 1, dst)
		}
	}
	if err == nil {
		_ = conn.SetDeadline(time.Time{})
	}
	return err
}

func (u *Upstream) httpConnect(conn net.Conn, dst string) error {
	request := fmt.Sprintf("CONNECT %s HTTP/1.1\r\nHost: %s\r\n", dst, dst)
	if u.Username != "" {
		token := base64.StdEncoding.EncodeToString([]byte(u.Username + ":" + u.Password))
		request += "Proxy-Authorization: Basic " + token + "\r\n"
	}
	if _, err := io.WriteString(conn, request+"\r\n"); err != nil {
		return err
	}
	// Read the response head byte by byte: nothing of the tunnel's data may be consumed.
	reader := bufio.NewReaderSize(&byteReader{conn}, 1)
	status, err := reader.ReadString('\n')
	if err != nil {
		return err
	}
	if err := u.connectStatus(status); err != nil {
		return err
	}
	for {
		line, err := reader.ReadString('\n')
		if err != nil {
			return err
		}
		if line == "\r\n" || line == "\n" {
			return nil
		}
	}
}

// connectStatus reads the status line of an answer to CONNECT.
func (u *Upstream) connectStatus(line string) error {
	fields := strings.Fields(line)
	if len(fields) < 2 || !strings.HasPrefix(fields[0], "HTTP/") {
		return errOtherKind
	}
	code, err := strconv.Atoi(fields[1])
	switch {
	case err != nil:
		return errOtherKind
	case code == http.StatusOK:
		return nil
	case code == http.StatusProxyAuthRequired:
		return u.loginError()
	default:
		return &refusedTarget{strings.TrimSpace(fmt.Sprintf("HTTP %d %s", code, http.StatusText(code)))}
	}
}

// byteReader reads one byte per call, so a bufio.Reader over it never reads ahead.
type byteReader struct{ c net.Conn }

func (b *byteReader) Read(p []byte) (int, error) {
	if len(p) > 1 {
		p = p[:1]
	}
	return b.c.Read(p)
}

func (u *Upstream) socks4Connect(conn net.Conn, dst string) error {
	ap, err := netip.ParseAddrPort(dst)
	if err != nil || !ap.Addr().Is4() {
		return fmt.Errorf("SOCKS4 needs an IPv4 address, got %s", dst)
	}
	ip := ap.Addr().As4()
	request := []byte{4, 1, byte(ap.Port() >> 8), byte(ap.Port())}
	request = append(request, ip[:]...)
	request = append(append(request, []byte(u.Username)...), 0)
	if _, err := conn.Write(request); err != nil {
		return err
	}
	reply := make([]byte, 8)
	if _, err := io.ReadFull(conn, reply); err != nil {
		return err
	}
	switch {
	case reply[0] != 0 && reply[0] != 4: // some answer with their version
		return errOtherKind
	case reply[1] == 0x5a:
		return nil
	case reply[1] == 0x5c || reply[1] == 0x5d: // the user id was not accepted
		return u.loginError()
	default:
		return &refusedTarget{fmt.Sprintf("SOCKS4 code 0x%02x", reply[1])}
	}
}

// socks5Handshake: method negotiation and, when needed, user / password authentication (RFC 1928, 1929).
func (u *Upstream) socks5Handshake(conn net.Conn) error {
	methods := []byte{5, 1, 0}
	if u.Username != "" {
		methods = []byte{5, 2, 0, 2}
	}
	if _, err := conn.Write(methods); err != nil {
		return err
	}
	reply := make([]byte, 2)
	if _, err := io.ReadFull(conn, reply); err != nil {
		return err
	}
	if reply[0] != 5 {
		return errOtherKind
	}
	switch reply[1] {
	case 0:
		return nil
	case 2:
		if u.Username == "" {
			return errNeedsLogin
		}
		if len(u.Username) > 255 || len(u.Password) > 255 {
			return errLongLogin
		}
		auth := []byte{1, byte(len(u.Username))}
		auth = append(auth, u.Username...)
		auth = append(auth, byte(len(u.Password)))
		auth = append(auth, u.Password...)
		if _, err := conn.Write(auth); err != nil {
			return err
		}
		if _, err := io.ReadFull(conn, reply); err != nil {
			return err
		}
		if reply[1] != 0 {
			return errLogin
		}
		return nil
	default:
		return u.loginError() // no method in common: it wants another way to log in than the one offered
	}
}

// socks5Request sends a CONNECT (1) or UDP ASSOCIATE (3) request and returns the bound address of the reply.
func socks5Request(conn net.Conn, command byte, dst string) (netip.AddrPort, error) {
	ap, err := netip.ParseAddrPort(dst)
	if err != nil || !ap.Addr().Is4() {
		return netip.AddrPort{}, fmt.Errorf("SOCKS5 needs an IPv4 address, got %s", dst)
	}
	ip := ap.Addr().As4()
	request := []byte{5, command, 0, 1}
	request = append(request, ip[:]...)
	request = binary.BigEndian.AppendUint16(request, ap.Port())
	if _, err := conn.Write(request); err != nil {
		return netip.AddrPort{}, err
	}
	head := make([]byte, 4)
	if _, err := io.ReadFull(conn, head); err != nil {
		return netip.AddrPort{}, err
	}
	if head[1] != 0 {
		return netip.AddrPort{}, &refusedTarget{socks5Refusal(head[1])}
	}
	var addr netip.Addr
	switch head[3] {
	case 1:
		b := make([]byte, 4)
		if _, err := io.ReadFull(conn, b); err != nil {
			return netip.AddrPort{}, err
		}
		addr = netip.AddrFrom4([4]byte(b))
	case 4:
		b := make([]byte, 16)
		if _, err := io.ReadFull(conn, b); err != nil {
			return netip.AddrPort{}, err
		}
		addr = netip.AddrFrom16([16]byte(b))
	case 3:
		n := make([]byte, 1)
		if _, err := io.ReadFull(conn, n); err != nil {
			return netip.AddrPort{}, err
		}
		if _, err := io.ReadFull(conn, make([]byte, n[0])); err != nil {
			return netip.AddrPort{}, err
		}
	default:
		return netip.AddrPort{}, fmt.Errorf("SOCKS5 reply address type %d", head[3])
	}
	port := make([]byte, 2)
	if _, err := io.ReadFull(conn, port); err != nil {
		return netip.AddrPort{}, err
	}
	return netip.AddrPortFrom(addr, binary.BigEndian.Uint16(port)), nil
}
