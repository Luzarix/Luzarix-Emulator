// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"encoding/binary"
	"fmt"
	"io"
	"log"
	"os"
	"sync"
	"sync/atomic"

	"gvisor.dev/gvisor/pkg/buffer"
	"gvisor.dev/gvisor/pkg/tcpip/stack"
)

// Every message on crosvm's frame pipe is a virtio-net header (virtio_net_hdr_mrg_rxbuf, 12 bytes, little endian)
// followed by one Ethernet frame.
const (
	vnetHeaderSize      = 12
	vnetNeedsCsum       = 1
	maxMessage          = vnetHeaderSize + 65536
	vnetGSONone    byte = 0
)

// traceLeft: frames still to describe on stderr when LUZ_NET_TRACE=1 (diagnostics of the first frames only).
var traceLeft atomic.Int64

func init() {
	if os.Getenv("LUZ_NET_TRACE") == "1" {
		traceLeft.Store(200)
	}
}

// trace describes a frame: direction, Ethernet type, and for IPv4 the protocol and the addresses.
func trace(direction string, header, frame []byte) {
	if traceLeft.Add(-1) < 0 || len(frame) < 14 {
		return
	}
	line := fmt.Sprintf("%s %d bytes vnet=%x type=%04x", direction, len(frame), header, binary.BigEndian.Uint16(frame[12:14]))
	if binary.BigEndian.Uint16(frame[12:14]) == 0x0800 && len(frame) >= 34 {
		ip := frame[14:]
		line += fmt.Sprintf(" proto=%d %d.%d.%d.%d -> %d.%d.%d.%d", ip[9], ip[12], ip[13], ip[14], ip[15], ip[16], ip[17], ip[18], ip[19])
		ihl := int(ip[0]&0x0f) * 4
		if (ip[9] == 6 || ip[9] == 17) && len(ip) >= ihl+4 {
			line += fmt.Sprintf(" ports %d -> %d", binary.BigEndian.Uint16(ip[ihl:]), binary.BigEndian.Uint16(ip[ihl+2:]))
		}
	}
	log.Print(line)
}

// serveLink moves frames between the pipe connection and the stack until the connection ends.
func (n *Netstack) serveLink(ctx context.Context, conn io.ReadWriter) error {
	var writeMu sync.Mutex
	write := func(frame []byte) error {
		message := make([]byte, vnetHeaderSize, vnetHeaderSize+len(frame))
		binary.LittleEndian.PutUint16(message[10:12], 1) // num_buffers
		message = append(message, frame...)
		trace("out", message[:vnetHeaderSize], frame)
		writeMu.Lock()
		defer writeMu.Unlock()
		_, err := conn.Write(message)
		if err == nil {
			n.stats.TxBytes.Add(uint64(len(frame)))
		}
		return err
	}

	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	go func() {
		for {
			pkt := n.link.ReadContext(ctx)
			if pkt == nil {
				return
			}
			view := pkt.ToView()
			frame := append([]byte(nil), view.AsSlice()...)
			view.Release()
			pkt.DecRef()
			if err := write(frame); err != nil {
				log.Printf("link write: %v", err)
				cancel()
				return
			}
		}
	}()

	buf := make([]byte, maxMessage)
	for {
		k, err := conn.Read(buf)
		if err != nil {
			return err
		}
		if k <= vnetHeaderSize+14 {
			continue
		}
		n.stats.RxBytes.Add(uint64(k - vnetHeaderSize))
		frame := buf[vnetHeaderSize:k]
		header := buf[:vnetHeaderSize]
		trace("in", header, frame)
		if header[1] != vnetGSONone {
			// A large segment the guest left to the device: the net device offers no TSO, so this is not expected.
			n.stats.Dropped.Add(1)
			continue
		}
		if header[0]&vnetNeedsCsum != 0 {
			completeChecksum(frame, binary.LittleEndian.Uint16(header[6:8]), binary.LittleEndian.Uint16(header[8:10]))
		}
		if reply := dhcpReply(frame); reply != nil {
			if err := write(reply); err != nil {
				return err
			}
			continue
		}
		pkt := stack.NewPacketBuffer(stack.PacketBufferOptions{Payload: buffer.MakeWithData(append([]byte(nil), frame...))})
		n.link.InjectInbound(0, pkt)
		pkt.DecRef()
	}
}

// completeChecksum finishes a partial checksum (VIRTIO_NET_HDR_F_NEEDS_CSUM): the field at start+offset holds the
// pseudo-header sum; the ones' complement sum from `start` to the end goes into it.
func completeChecksum(frame []byte, start, offset uint16) {
	at := int(start) + int(offset)
	if int(start) >= len(frame) || at+2 > len(frame) {
		return
	}
	var sum uint32
	data := frame[start:]
	for i := 0; i+1 < len(data); i += 2 {
		sum += uint32(binary.BigEndian.Uint16(data[i : i+2]))
	}
	if len(data)%2 == 1 {
		sum += uint32(data[len(data)-1]) << 8
	}
	for sum>>16 != 0 {
		sum = sum&0xffff + sum>>16
	}
	binary.BigEndian.PutUint16(frame[at:at+2], ^uint16(sum))
}
