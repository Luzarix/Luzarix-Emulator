# luz-net — the device's own network stack

One process per device (ADR 0024): crosvm's slirp process relays the device's virtio-net frames to its named pipe
(crosvm patch 0014, `LUZ_NET_PIPE`), and the frames end in a userspace TCP/IP stack — gVisor's — instead of libslirp.

- **The guest's link:** ARP; DHCP and the agent's static setup both give the addresses libslirp gave (device
  `10.0.2.15/24`, gateway `10.0.2.2`, DNS `10.0.2.3`); IPv4 only; the gateway answers ping; the host itself is not
  reachable from the device (as with libslirp).
- **Every TCP connection and UDP flow** ends in the stack and is opened again by the host: directly, or through the
  device's upstream proxy — HTTP `CONNECT`, SOCKS4, SOCKS5 (TCP `CONNECT`, UDP `ASSOCIATE`), with a user name and
  password when given.
- **DNS** to `10.0.2.3` (UDP and TCP): the host's DNS servers without a proxy; with one, DNS over HTTPS to `1.1.1.1` /
  `8.8.8.8` through the proxy.
- **No leaks:** with a proxy nothing leaves the host except to the proxy — UDP it cannot carry (HTTP, SOCKS4) is
  dropped, a proxy that fails is a failed connection, never a direct one.
- **Another proxy** while the device runs: what is open ends, and so does a connection that was still being opened
  through the proxy before; new ones go through the new proxy.

```
luz-net --pipe \\.\pipe\luzarix-net-<device> [--proxy socks5://user:password@host:port | --proxy -]
```

`--proxy -` reads the proxy from the first line of stdin: every program of the user can read a command line, and the
proxy has a password. `luzvm` starts it so.

Control on stdin / stdout, one JSON object per line: `{"id":1,"method":"proxy","params":{"url":"…"}}` (empty url:
direct; open connections are closed), `{"id":2,"method":"stats"}` (`rx_bytes` from the guest, `tx_bytes` to it, `tcp_connections`,
`udp_flows`, `dns_queries`, `dropped`, `failed`, `upstream`). The first line out is `{"event":"ready",…}`; the
program ends when its stdin closes. `LUZ_NET_TRACE=1` logs the first 200 frames on stderr. The runtime drives it
(`vmm/crates/services/luz-links`: LVMP `net.proxy.set`, `net.stats`).

```
luz-net check
```

tells whether a device would reach the internet through a proxy ([ADR 0049](../../docs/adr/0049-list-of-proxies.md)): one line
`{"url":"socks5://…"}` on stdin, one line on stdout, `{"ok":true,"latency_ms":85,"exit_ip":"…","country":"DE","city":"Berlin","time_zone":"Europe/Berlin","network":"AS…",`
`"system":"linux","udp":true}` or `{"ok":false,"udp":false,"error":"…"}`; the exit code is 0 for both. It opens a connection to `1.1.1.1:443` through the proxy, as a device
does (`8.8.8.8` when that fails), reads the exit address there and, with SOCKS5, asks one DNS question over UDP; at most 20 seconds, and
nothing goes out directly. Place and system of the exit come from services asked through the proxy ([ADR 0052](../../docs/adr/0052-what-sites-see-of-a-proxy.md)); `"several_exits":true`: two
connections left by different addresses. `"service":"https://…"` in the line takes another service for the exit address, `"known":"<exit address>"` leaves out place and system when it is still the exit. The address never is an argument or in a log.

## Build and test

```
python host/netstack/build.py --out <folder>     # luz-net.exe, licences of everything linked, luz-net.json
go test ./...                                     # in host/netstack: proxies (fake ones), DHCP, a guest stack behind it
```

Go 1.27 (`go.mod` pins the toolchain; `GOTOOLCHAIN=auto` fetches it). gVisor comes from its `go` branch (the
repository's Bazel tree does not build with `go build`). `host/runtime/tools/build_pack.py --netstack <folder>` puts
the binary and `third-party/luz-net/` into the runtime pack. Live check: `tests/spikes/a4-net/proxy_check.py`.

## Licences

luz-net: Apache-2.0. Linked in: Go's runtime and standard library, `golang.org/x/{sys,time,exp}` (BSD-3-Clause),
gVisor and `google/btree` (Apache-2.0), `Microsoft/go-winio` (MIT).
