// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"net/netip"
	"unsafe"

	"golang.org/x/sys/windows"
)

// hostDNSServers: the IPv4 DNS servers of the host's adapters that are up, then a public one.
func hostDNSServers() []netip.AddrPort {
	var servers []netip.AddrPort
	size := uint32(15000)
	for attempt := 0; attempt < 3; attempt++ {
		buf := make([]byte, size)
		first := (*windows.IpAdapterAddresses)(unsafe.Pointer(&buf[0]))
		err := windows.GetAdaptersAddresses(windows.AF_INET, windows.GAA_FLAG_SKIP_ANYCAST|windows.GAA_FLAG_SKIP_MULTICAST,
			0, first, &size)
		if err == windows.ERROR_BUFFER_OVERFLOW {
			continue
		}
		if err != nil {
			break
		}
		seen := map[netip.Addr]bool{}
		for adapter := first; adapter != nil; adapter = adapter.Next {
			if adapter.OperStatus != windows.IfOperStatusUp {
				continue
			}
			for dns := adapter.FirstDnsServerAddress; dns != nil; dns = dns.Next {
				addr, ok := netip.AddrFromSlice(dns.Address.IP())
				if !ok {
					continue
				}
				addr = addr.Unmap()
				if addr.Is4() && !seen[addr] && !addr.IsUnspecified() {
					seen[addr] = true
					servers = append(servers, netip.AddrPortFrom(addr, 53))
				}
			}
		}
		break
	}
	return append(servers, netip.MustParseAddrPort("1.1.1.1:53"))
}
