# 0024 — The device's network: an own userspace stack per device, upstream proxy without leaks

- Status: accepted (stage A4, WU-A4-04)
- Date: 2026-12-19

## Context

A device reaches the internet through crosvm's virtio-net device and libslirp. On Windows crosvm runs the net
device as a vhost-user backend in one child process and libslirp in another (`run-slirp`); the two exchange
Ethernet frames over a message-framed named pipe, one frame per message (`net_util/src/slirp/sys/windows.rs`).
libslirp cannot send a device's traffic through an upstream proxy, so `luz-config`'s `network.proxy` (1.1) is
refused today, and LVMP's `net.proxy.set` / `net.stats` (1.1, ADR 0004) have no implementation. A device that
should appear behind a proxy must not leak anything around it — no direct TCP or UDP, no DNS through the host's
resolver.

## Decision

- **crosvm keeps its net device and the frame pipe.** Patch 0014: when the environment names `LUZ_NET_PIPE`, the
  `run-slirp` child does not start libslirp; it connects to that named pipe (message mode) and relays frames both
  ways until it is told to stop. Without the variable nothing changes (libslirp as before).
- **`luz-net`** (`host/netstack`, Go, the TCP/IP stack of gVisor, Apache-2.0): one process per device, started by
  the runtime before crosvm, serving the pipe `\\.\pipe\luzarix-net-<device>` (the current user only). In it:
  - The guest's link: ARP, DHCP (the addresses libslirp gave: device `10.0.2.15/24`, gateway `10.0.2.2`, DNS
    `10.0.2.3`, so images and the agent's network setup stay as they are), IPv4 only (no IPv6 route is offered,
    IPv6 frames are dropped), ICMP echo answered for the gateway only.
  - Every TCP connection and UDP flow of the guest ends in the stack and is opened again by the host: directly, or
    through the device's **upstream proxy** — HTTP `CONNECT` (TCP), SOCKS4 / SOCKS4a (TCP), SOCKS5 (TCP `CONNECT`,
    UDP `ASSOCIATE`), with a user name and password when given.
  - **DNS** (UDP and TCP port 53 to the DNS address) is answered by `luz-net`: directly through the host's DNS
    servers, or with a proxy as DNS over HTTPS (RFC 8484, `1.1.1.1`, then `8.8.8.8`) *through the proxy* — port 443
    passes proxies that refuse port 53.
  - **No leaks with a proxy:** nothing of the device leaves the host except to the proxy. UDP the proxy cannot carry
    (HTTP, SOCKS4) is dropped and counted; so is everything that is neither TCP, UDP nor the gateway's ICMP. A proxy
    that fails is a failed connection for the app, never a fallback to direct.
  - Control on its stdin / stdout, one JSON object per line: `proxy` (set or clear the upstream; new connections use
    it, the open ones are closed), `stats` (bytes, open TCP connections, UDP flows, DNS queries, dropped packets).
- **The runtime** (`luzrt` now, the Rust runtime of WU-A4-06 later) starts `luz-net` when the runtime pack has it,
  passes the device's proxy from `network.proxy` (the URL form of `luz-config`), and answers LVMP `net.proxy.set` and
  `net.stats` through it; LVMP 1.10 adds `socks4` to `ProxyKind`. The service stops refusing `network.proxy` when
  the pack has `luz-net`.
- Network conditions (`net.conditions.*`) stay in the guest (netem, A5) for now; `luz-net` can take them later.

## Consequences

- One more process per device (a Go binary of a few MB, a few MB of memory); libslirp, GLib and their LGPL notices
  can leave the runtime pack once every device uses `luz-net`.
- The guest sees the same network as before; apps see the proxy's address. QUIC over a proxy without UDP fails and
  apps fall back to TCP — by design, never a leak.
- crosvm's frame relay adds one pipe hop per frame; measured with the first version.
- Leak check: with a local test proxy, the open sockets of `luz-net` reach the proxy only, and every site the device
  opened appears in the proxy's log.

## Evidence (2026-12-19)

- `host/netstack` tests: a gVisor guest stack behind `luz-net` reaches an echo through a fake HTTP CONNECT, SOCKS4 and
  SOCKS5 proxy (with a password), UDP through SOCKS5 `ASSOCIATE`; behind an HTTP proxy its UDP is dropped and the proxy
  sees nothing; a proxy that refuses is never bypassed.
- Live (`tests/spikes/a4-net/proxy_check.py`; image luz26, runtime pack 0.2.8, release `luzd`, a SOCKS5 proxy on
  loopback): the gateway answers 9.4 s after the boot, Android validates the network 12.8 s after it (Wi-Fi) and
  18.9 s (mobile network, DE); `example.com` resolves (DoH through the proxy), HTTP 200 through the proxy; the proxy saw
  DoH, the connectivity checks, the site and NTP over UDP; **the only socket of `luz-net` is the proxy's**.
  `net.proxy.set` to direct and back works live; without a proxy the same checks pass with the host's DNS.
- A 30 MB download in the guest (direct, the guest's receive counter sampled every second): `luz-net` ≈ 151 Mbit/s,
  libslirp (pack 0.2.7) ≈ 34 Mbit/s on the same PC and connection.
