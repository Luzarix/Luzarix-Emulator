# 0052 — What sites see of a proxy (lea/1 1.9)

- Status: accepted
- Date: 2026-12-28

## Context

The check of [ADR 0049](0049-list-of-proxies.md) tells that a proxy works, its exit address and its country. Whoever buys proxies for the
devices of a test wants to know more before picking one: where the exit is, whether it belongs to a phone or to a Windows server, whether the
address stays. Luzarix Browser shows this for the same proxies, and people who use both expect it here.

## Decision

- **More facts in a check**, each left out when nobody tells it: `city` and its `location`, `time_zone`, `network`, `system`, `exit_lasts_s`. A check never fails for one of them.
- **Place, time zone and network** come from `https://ipinfo.io/json`, asked through the proxy. The Browser keeps a table of all addresses for this
  (119 MB, renewed every month); one question for each new exit address is enough for a list of proxies. The country is taken from the same
  answer as the city, so that the two agree; Cloudflare's stays when there is no other.
- **The system** is the family told by the order of the options in the TCP handshake the exit makes, as a site sees it: `mss, sackOK` is Linux and so Android;
  `mss, nop, wscale` is Windows with a time to live above 64, else Apple. `https://tls.peet.ws/api/all` shows a caller its handshake; when it is silent for
  2.5 s, `https://tcpip.incolumitas.com/classify` is asked too. This is what the proxy does, not the device: the connection a site sees is opened by the proxy.
- **How long an exit address lasts** shows only from check to check: an address that came after one and went before the next lasted at most the time between them. `proxies.rotate`
  does not count. Two connections of one check from different addresses are 0: each connection has another one.
- **Known facts are not asked for again** while the exit address stays: `luz-net check` gets it with the question (`known`).
- **`service`** of `proxies.check` and `proxies.rotate` names another service for the exit address: some proxies do not let everything through, and some people trust their own
  server more. It decides alone; neither `1.1.1.1` nor `8.8.8.8` takes its place. Its answer may be the bare address, Cloudflare's lines or an object with `ip`.
- **All of it goes through the proxy, names of hosts too** (DNS over HTTPS, as a device behind the proxy does). What the services see is the exit of the proxy: neither this computer nor
  the proxy's address or login. No program name is sent, so nobody learns from a check whose exit it is.
- Clients call a proxy **home-like** when it works, carries UDP, has the system of the device (`linux`) and does not change its address by itself within six hours. That is a word for people,
  made of the facts above; the service does not know it.

## Not in it

- Nothing about the device is changed after these facts. It is a view of the proxy the user rents, to pick one that fits, not a disguise (ADR 0009).
- No list of "bad" addresses and no score: such services want the address together with a key, and disagree with each other.

## Consequences

- Three more services see the exit address of a proxy when somebody checks it. ADR 0049 said none would; `docs/api.md` names them.
- `ipinfo.io` answers a thousand questions a day from one address without an account. Behind a shared exit the place can be missing.
- A runtime pack with a new `luz-net` (0.2.22); an older one ignores `service` and `known`, and its answer has fewer facts.
