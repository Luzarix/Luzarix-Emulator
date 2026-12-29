# 0049 — A list of proxies for the devices (lea/1 1.9, luz-config 1.4)

- Status: accepted
- Date: 2026-12-24

## Context

A device takes a proxy as a URL in its configuration (`network.proxy`, ADR 0024). Whoever runs ten devices keeps the proxies in a text file,
types each one into a device, learns only inside Android whether it works, and has to change every device when a provider gives a new
password. The password stands in the device's files as plain text. Luzarix Browser has a list of proxies with checks; people who use both
expect the same here.

## Decision

- **The service keeps the list**, not the Manager: `proxies.list`, `add`, `import`, `update`, `delete`, `check`, `rotate` and the event
  `proxy.changed` (the list or a check in it changed; clients ask again). So `luzctl`, scripts and the Manager see one list. At most 2000.
- **A device names a proxy of the list by its id**: `network.proxy_id` in `luz-config`, instead of `network.proxy`, which stays for clients that
  keep proxies themselves. Both at once are `invalid_params`. The service puts the address in at each start, so a changed proxy reaches every device that names it.
- **Never direct by accident.** A device whose proxy is not in the list, or cannot be opened, does not start (`not_found`, `resource`, detail
  `config.network.proxy_id`). Deleting a proxy devices use is a `conflict` with their ids; `detach` takes it out of stopped devices, whose person
  was told that they connect directly from then on; a running device keeps it a `conflict`.
- **A change reaches running devices at once** through LVMP `net.proxy.set`: a changed proxy of the list, and `devices.update` with a configuration that differs from the
  kept one in the proxy alone, which needs no stopped device any more. Open connections of the device are closed, as the ADR 0024 says. When the device refuses, nothing is kept and the call says so.
- **Secrets are sealed.** `<data>/proxies/proxies.json` holds password and rotation link sealed for the user of this computer (DPAPI on Windows;
  Keychain with the macOS port, until then a proxy with a password is refused there). They go in and never come out: `ProxyInfo` says `has_password` and `can_rotate`. A list copied
  to another computer stays readable but for them, and says so (`problem`). The address with its password reaches the device's runtime through its environment, not through
  `device.json`; the runtime takes it out before it starts anything else.
- **The check is made by what carries the device**: `luz-net check`, one process for a check, the proxy on its standard input. It uses the code of ADR 0024, so
  "works" means that a device works: a connection through the proxy to `1.1.1.1:443` (the time of it is the latency), the exit address and its country from
  `https://1.1.1.1/cdn-cgi/trace`, and for SOCKS5 a DNS question over UDP. These are the addresses a device's DNS already goes to; what else is asked since
  [ADR 0052](0052-what-sites-see-of-a-proxy.md) stands there. When Cloudflare cannot be reached through the proxy, `8.8.8.8` decides, and the exit address stays unknown. Nothing goes out directly. 8 s for each step (4 s for UDP, which many proxies accept and do not carry), 20 s in all.
  Without a runtime pack that can check, the methods answer `not_supported` with the detail `runtime`.
- **A failed check is a result** (`ok: false` with the reason), not an error of the call. `check` with a `url` tries one that is not in the list. Checking many is the client's loop, eight at a time at most in the service, so it can show progress and stop.
- **Rotation**: the service calls the proxy's rotation link itself (`GET`, 30 s, any 2xx answer), waits until the proxy answers again and checks it.
  It asks the runtime pack first whether it can check, so an old one refuses before the address is changed. A provider answers before the address changes: a check that
  finds the exit address of the last one is made again for 20 s, one that finds no working proxy for 60 s.
- **Rights**: all of `proxies.*` and its event need `manage` (ADR 0044), as proxies in configurations do.

## Not in it

- No check in the background: each costs traffic people pay for. A device behind a proxy that stopped working says so when it is checked.
- No language after the country of the exit; the device keeps the choice of its person. The time zone follows it since
  [ADR 0053](0053-time-zone-and-place.md).
- `https://` proxies (TLS to the proxy itself): what is sold as "HTTPS proxy" is nearly always `http://`, and the import says so.

## Consequences

- `device.json` of a device with a proxy of the list has the word `listed` in the place of an address. It is none, so a runtime that does not know the list, or lost the
  address on the way, ends with a failed start of `luz-net` instead of a direct connection. The interim runtime `luzrt` refuses to start such a device.
- A saved Android goes on with the address the list has now: the proxy never was a part of what a saved state must match.
- `devices.update` with a configuration and the start of the same device exclude each other (`busy`): a device could start with the configuration from before its proxy.
- `proxies.add` and `proxies.import` leave out only the same proxy with the same user and the same password: some providers keep the session, and so the exit address, in the
  password, and a list of a hundred lines differs in nothing else. An entry whose password does not open is never "the same", so a list can be imported again on another computer.
- The diagnostic bundle hides all proxies of the list, not only the device's: no document of the device has their addresses any more to learn them from.
- A runtime pack with a new `luz-net` (0.2.20; no older one was released). With an older pack a device with a proxy does not start, and never goes direct.
- `proxies.update` without a password keeps the stored one only while host and user name stay: a program with the right to manage could otherwise learn it by naming a host of
  its own.
- `luz-net` gets the device's proxy on its standard input, not on its command line, which every program of the same user can read.
- Tests: the store (sealing, a damaged file, a list of another user), import lines, every refusal to go direct; `luz-net check` against the fake proxies of its tests; live: a device
  with a proxy of the list, the proxy changed while it runs, its sockets.
