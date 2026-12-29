// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"encoding/binary"
	"net/netip"
)

// The guest's addresses: the ones libslirp gave, so images and the agent's network setup stay as they are.
var (
	guestAddr   = netip.MustParseAddr("10.0.2.15")
	gatewayAddr = netip.MustParseAddr("10.0.2.2")
	dnsAddr     = netip.MustParseAddr("10.0.2.3")
	netmask     = [4]byte{255, 255, 255, 0}
	gatewayMAC  = [6]byte{0x52, 0x55, 0x0a, 0x00, 0x02, 0x02}
)

const (
	leaseSeconds = 86400
	dhcpServer   = 67
	dhcpClient   = 68
)

// dhcpReply answers a guest frame that is a DHCP request with a whole reply frame; nil when the frame is not one
// or needs no answer. `frame` is an Ethernet frame without the virtio-net header.
func dhcpReply(frame []byte) []byte {
	// Ethernet (14) + IPv4 (20, no options in DHCP clients) + UDP (8) + BOOTP (236) + cookie (4).
	if len(frame) < 14+20+8+240 || binary.BigEndian.Uint16(frame[12:14]) != 0x0800 {
		return nil
	}
	ip := frame[14:]
	ihl := int(ip[0]&0x0f) * 4
	if ip[9] != 17 || len(ip) < ihl+8+240 {
		return nil
	}
	udp := ip[ihl:]
	if binary.BigEndian.Uint16(udp[2:4]) != dhcpServer {
		return nil
	}
	bootp := udp[8:]
	if bootp[0] != 1 || binary.BigEndian.Uint32(bootp[236:240]) != 0x63825363 {
		return nil
	}
	var reply byte
	switch dhcpMessageType(bootp[240:]) {
	case 1: // DISCOVER
		reply = 2 // OFFER
	case 3, 8: // REQUEST, INFORM
		reply = 5 // ACK
	default:
		return nil
	}
	var clientMAC [6]byte
	copy(clientMAC[:], bootp[28:34])
	return buildDHCPReply(reply, bootp[4:8], bootp[10:12], clientMAC)
}

func dhcpMessageType(options []byte) byte {
	for i := 0; i < len(options); {
		code := options[i]
		if code == 255 {
			break
		}
		if code == 0 {
			i++
			continue
		}
		if i+1 >= len(options) {
			break
		}
		size := int(options[i+1])
		if code == 53 && size >= 1 && i+2 < len(options) {
			return options[i+2]
		}
		i += 2 + size
	}
	return 0
}

func buildDHCPReply(kind byte, xid, flags []byte, clientMAC [6]byte) []byte {
	bootp := make([]byte, 240)
	bootp[0], bootp[1], bootp[2] = 2, 1, 6
	copy(bootp[4:8], xid)
	copy(bootp[10:12], flags)
	guest, gateway := guestAddr.As4(), gatewayAddr.As4()
	copy(bootp[16:20], guest[:])   // yiaddr
	copy(bootp[20:24], gateway[:]) // siaddr
	copy(bootp[28:34], clientMAC[:])
	binary.BigEndian.PutUint32(bootp[236:240], 0x63825363)
	dns := dnsAddr.As4()
	options := []byte{53, 1, kind, 54, 4}
	options = append(options, gateway[:]...)
	options = append(options, 51, 4)
	options = binary.BigEndian.AppendUint32(options, leaseSeconds)
	options = append(options, 1, 4)
	options = append(options, netmask[:]...)
	options = append(options, 3, 4)
	options = append(options, gateway[:]...)
	options = append(options, 6, 4)
	options = append(options, dns[:]...)
	options = append(options, 255)
	payload := append(bootp, options...)

	udp := make([]byte, 8, 8+len(payload))
	binary.BigEndian.PutUint16(udp[0:2], dhcpServer)
	binary.BigEndian.PutUint16(udp[2:4], dhcpClient)
	binary.BigEndian.PutUint16(udp[4:6], uint16(8+len(payload)))
	udp = append(udp, payload...) // UDP checksum 0: optional over IPv4

	ip := make([]byte, 20, 20+len(udp))
	ip[0], ip[8], ip[9] = 0x45, 64, 17
	binary.BigEndian.PutUint16(ip[2:4], uint16(20+len(udp)))
	copy(ip[12:16], gateway[:])
	copy(ip[16:20], []byte{255, 255, 255, 255})
	binary.BigEndian.PutUint16(ip[10:12], ipChecksum(ip))
	ip = append(ip, udp...)

	frame := make([]byte, 14, 14+len(ip))
	copy(frame[0:6], []byte{0xff, 0xff, 0xff, 0xff, 0xff, 0xff})
	copy(frame[6:12], gatewayMAC[:])
	binary.BigEndian.PutUint16(frame[12:14], 0x0800)
	return append(frame, ip...)
}

func ipChecksum(header []byte) uint16 {
	var sum uint32
	for i := 0; i+1 < len(header); i += 2 {
		sum += uint32(binary.BigEndian.Uint16(header[i : i+2]))
	}
	for sum>>16 != 0 {
		sum = sum&0xffff + sum>>16
	}
	return ^uint16(sum)
}
