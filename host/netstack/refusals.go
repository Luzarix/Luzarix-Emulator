// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"crypto/x509"
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"syscall"
)

// What a proxy answers when it does not do what was asked, in words for people. None of them carries a password or
// text of the proxy.
var (
	errNeedsLogin = errors.New("the proxy asks for a user name and a password")
	errLogin      = errors.New("the proxy refused the user name or the password")
	errLongLogin  = errors.New("the user name and the password can have at most 255 bytes each")
	errOtherKind  = errors.New("the answer is not one of this kind of proxy: is it http, socks4 or socks5?")
	errNoSuchName = errors.New("the service that tells the exit address is not known by this name")
)

// refusedTarget: the proxy works, but did not open the connection to this destination; another one may do.
type refusedTarget struct{ code string }

func (r *refusedTarget) Error() string {
	return fmt.Sprintf("the proxy did not open the connection (%s)", r.code)
}

// loginError names what is wrong with the login: none was given, or it was refused.
func (u *Upstream) loginError() error {
	if u.Username == "" {
		return errNeedsLogin
	}
	return errLogin
}

// socks5Refusal names a reply code of RFC 1928.
func socks5Refusal(code byte) string {
	names := []string{"", "general failure", "not allowed by its rules", "network unreachable", "host unreachable",
		"connection refused", "time to live expired", "command not supported", "address type not supported"}
	if int(code) < len(names) && code != 0 {
		return "SOCKS5: " + names[code]
	}
	return fmt.Sprintf("SOCKS5 code %d", code)
}

// Codes of Winsock, which Go's names of the same errors do not match.
const (
	wsaNetworkUnreachable = syscall.Errno(10051)
	wsaConnectionReset    = syscall.Errno(10054)
	wsaConnectionRefused  = syscall.Errno(10061)
	wsaHostUnreachable    = syscall.Errno(10065)
)

func isAny(err error, codes ...syscall.Errno) bool {
	for _, code := range codes {
		if errors.Is(err, code) {
			return true
		}
	}
	return false
}

func timedOut(err error) bool {
	var timeout net.Error
	return errors.Is(err, context.DeadlineExceeded) || errors.Is(err, os.ErrDeadlineExceeded) ||
		(errors.As(err, &timeout) && timeout.Timeout())
}

// dialReason: why no connection to the proxy itself could be opened.
func (u *Upstream) dialReason(err error) string {
	var dns *net.DNSError
	switch {
	case errors.As(err, &dns) && dns.IsNotFound:
		return fmt.Sprintf("the host name %s is not known", u.Host)
	case errors.As(err, &dns):
		return fmt.Sprintf("the host name %s could not be looked up: does this computer have a connection?", u.Host)
	case isAny(err, syscall.ECONNREFUSED, wsaConnectionRefused):
		return fmt.Sprintf("nothing accepts connections at %s (connection refused)", u.address())
	case isAny(err, syscall.ENETUNREACH, syscall.EHOSTUNREACH, wsaNetworkUnreachable, wsaHostUnreachable):
		return fmt.Sprintf("there is no way to %s: does this computer have a connection?", u.address())
	case timedOut(err):
		return fmt.Sprintf("%s does not answer", u.address())
	default:
		return fmt.Sprintf("no connection to %s: %v", u.address(), err)
	}
}

// tunnelReason: why nothing went through the proxy although it was reached.
func tunnelReason(err error) string {
	var authority x509.UnknownAuthorityError
	var host x509.HostnameError
	var invalid x509.CertificateInvalidError
	var refused *refusedTarget
	for _, known := range []error{errNeedsLogin, errLogin, errLongLogin, errOtherKind, errNoSuchName} {
		if errors.Is(err, known) {
			return known.Error()
		}
	}
	switch {
	case errors.As(err, &refused):
		return refused.Error()
	case timedOut(err):
		return "the proxy accepts connections, but nothing comes through it"
	case errors.Is(err, io.EOF) || errors.Is(err, io.ErrUnexpectedEOF) ||
		isAny(err, syscall.ECONNRESET, wsaConnectionReset):
		return "the proxy closed the connection: are its kind (http, socks4, socks5) and its login right?"
	case errors.As(err, &authority) || errors.As(err, &host) || errors.As(err, &invalid):
		return "the proxy answers in the place of sites (their certificates are not valid through it)"
	default:
		return err.Error()
	}
}
