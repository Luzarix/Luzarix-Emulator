# 0031 — The service API over the network: a token always, TLS beyond this computer (lea/1 1.9)

- Status: accepted (task N1); tokens with fewer rights: [ADR 0044](0044-rights-of-tokens.md); checked by tests over loopback, not between two computers yet
- Date: 2026-12-23

## Context

- ADR 0010 keeps the service on the user's own pipe and reserves a WebSocket for later: off by default, a token required,
  TLS for every address but loopback.
- Who needs it: a program on another computer (a test runner, the user's own server) and a page of the user's own web
  application. Both want the same `lea/1` the local programs speak.
- What is behind it: every device of the user, with the accounts signed in on them, their screens and their network.
  Whoever is let in can do what the user can do with the devices. So the feature is judged by who it keeps out.

## Decision

### Off, and switched on by the user

- The member `network` of `settings.json` (`listen`: address and port) or `luzd --listen <address:port>`. Without either
  there is no socket at all. Reading the settings happens once, when the service starts.
- `listen` is an IP address, never a name: what a name points to can change. A member of `network` that is unknown or
  wrong switches the network **off** and `access.list` says why; a typing mistake never opens more than was meant.
- While the service listens it does not end by itself after the quiet period: nobody on another computer could start it.
- The service opens no firewall port and asks no router for one.

### Who gets in

- **A token, always**, on loopback too: every program and every web page of this computer can reach a loopback port, and
  other users of the computer can as well. 256 random bits from the system (`luz_` and 64 hex digits), made by
  `access.add`, shown once. The service keeps the SHA-256 only (`<data>/access/tokens.json`); a random value of that size
  needs no salt and no slow hash. Every token has a name and can be removed alone; removing it ends its open connections.
- The hash of what came is compared with every kept hash in constant time, without stopping at a match.
- It comes in `Authorization: Bearer <token>`, or, for a browser, which cannot set headers on a WebSocket, as the
  subprotocol `lea.token.<token>` next to `lea.1`; the answer names `lea.1` only. **Never in the address**: addresses end
  in logs, histories and the `Referer`, so an address with a query is refused, whatever is in it.
- Tokens are in no log, no error message, no event and no kept answer (below), and no command takes one as an argument.

### What is checked, in this order

1. Limits of connections, before a byte is read.
2. TLS, where it applies.
3. The request: `GET /lea/1`, HTTP/1.1, headers up to 16 KiB, no query.
4. `Host`: an IP address, `localhost`, or a name in `network.hosts`; on a loopback address only loopback ones. A page that
   makes its own name point to this computer (DNS rebinding) carries that name here.
5. `Origin`: absent (a program), or one of `network.origins`, compared whole. `null` is never accepted. A browser lets
   every page open a WebSocket to anywhere, and this header is the only thing that tells whose page it is.
6. The token. A wrong origin is refused before it, so a page learns nothing about tokens.
7. `session.hello`, as on the pipe.

### TLS

- Every address but loopback uses TLS, always. There is no setting to turn it off. On loopback it is plain unless
  `network.tls` is `true`.
- TLS 1.3 only: every client this API is for has it. No early data, so nothing of a session can be replayed.
- The certificate is the user's own (`network.certificate`, `network.key`, PEM), or one the service makes once and keeps
  (`<data>/access/certificate.pem`, `key.pem`). The latter proves nothing by itself: the client compares its SHA-256
  with the one `luzctl access list` shows, or trusts exactly this file. It is not a certificate authority, so trusting it
  gives nobody the means to make others. It does not run out; deleting both files
  makes the next start write another. If one of the two files is missing or cannot be read, the service does not listen
  rather than make another certificate under a client that pinned the first.

### Limits, before the token is known

| Limit | Value |
|---|---|
| Connections in all | 64 |
| Not signed in yet: in all / from one address (IPv6: one /64) | 16 / 8 |
| From the connection to a complete `session.hello` | 10 s |
| Received before that | 64 KiB |
| One message | 4 MiB, as on the pipe; a longer one ends the connection (close code 1009) |
| Calls of one connection that run at once | 32, then `busy` |
| Not read by the client | 64 MiB queued, 256 KiB of answers to its pings, or a write that waits for 20 s: the connection ends |
| Silence | a ping every 30 s, the end after 90 s without anything |

- **A wrong token is answered late**: 0.25 s, doubled with each one from the same address up to 8 s, forgotten after 10
  minutes. The wait is on the answer and not a ban of the address, so a right token always works: otherwise any program on
  the computer could lock the owner out. Guessing is hopeless anyway; the delay is there for load and noise. Refusals before
  the token (origin, host) are answered at once: they must not let a page hold the places of others.

### What a remote client may not do

One table (`luz-server`, `remote.rs`) names every method of the contract as allowed or refused with the reason; a method that
is not in it is refused, and a test fails until somebody decides. `session.hello` lists the allowed ones only, the others
answer `not_permitted`.

| Refused | Why |
|---|---|
| `service.shutdown` | Nobody there could start the service again |
| `access.*` | Access is given on the computer itself: a stolen token must not make others |
| `images.import`, `layers.add` | They read any path of this computer |
| `device.endpoint` | Names a pipe of this computer |

**`device.call` needs the same**, which the brief of this task did not foresee: it passes every LVMP method on, and some of
them touch the host. Refused are `display.screenshot` (writes a file to a path), `display.stream.*` (opens a pipe by name),
`display.frames` (names shared memory), `display.window.*` (opens a window on the desk), and `app.install`, `file.put` with
`transfer.cancel` (they send any file of this computer into a device, where the client could read it; ADR 0032). The screen over the
network is the WHIP stream (`stream.start`, ADR 0023). `snapshot.save`, `load`, `delete` and `golden.prepare` are refused
as well: the runtime does not have them yet, and their names become names of files here. Whoever builds them decides.

### Kept answers

The service keeps the answers of recent `request_id`s for retries, and so does every device, for all clients together. Over
the network that would let one client read the answer of another by its id, or put an answer there for it to find. So the
permission is checked before the kept answers are looked at, the id of a network client is replaced by a digest of its token
and the id, here and in the device, and the answers of `access.*` are not kept.

### The log

`luzd.log` gets a line when the service listens or why it does not, when a client signs in (address and the token's name), and
for the first wrong token of an address in 10 minutes. Nothing a client sent is written there.

## Threats

| Threat | What stands against it | What remains |
|---|---|---|
| Somebody in the same network listens or changes the traffic | TLS 1.3, the pinned certificate | A client that checks neither the fingerprint nor the certificate |
| Somebody in the same network tries to get in | The token, limits before it | None known |
| A page in the user's browser | `Origin`, `Host`, the token | An allowed origin's own holes: a script injected there acts as the page |
| Replay | TLS; no early data | — |
| A flood | Limits per address and in all, time limits | Availability: many addresses, or one program on this computer, can take all places. The pipe is not affected |
| A stolen token | Removing it ends its connections at once; it cannot make tokens or stop the service | Until then the thief has the devices |
| Traffic recorded today and opened later | Post-quantum key exchange where the client has it | Clients that only have the classical one |

## What this does not protect against

- **Whoever has a token has the devices**: reads their screens, starts, changes and deletes them, also those of other clients
  (`force`), reads their configuration with the user name and password of an upstream proxy, and makes the service
  connect to an address it names (`stream.start`), also one inside the user's network or on this computer. It also learns
  names of folders here, which contain the user's name (`service.info`, `runtime.list`). This is a token of the
  level `manage`; ADR 0044 has the lower ones. The client's name in `session.hello` proves nothing.
- **Other programs of the same user**, who can write `settings.json` and `tokens.json`, or use the pipe.
- **Another user of the same computer, on a plain loopback port**: while the service does not run, such a program can
  take the port and be given a token by a client that connects. `network.tls: true` closes this, with a client that checks
  the fingerprint.
- **The private key of the own certificate** and the hashes of the tokens lie in files that only the user can read, wherever
  the data folder is, but not behind a password. A volume without access lists (FAT32, exFAT) protects nothing.
- A client that keeps its token badly, or passes it to a page that others can open.
- Attacks on availability from the network, as above.
- A call that already runs when its token is removed is finished, like a call of a client that went away.

## Libraries

The brief expected `rustls` to come with `luz-stream`. It does not: the stream's DTLS runs on RustCrypto and HTTPS on the
system's SChannel. SChannel as a server wants the private key in the user's key store, and its TLS 1.3 depends on the
Windows version. So these come in, all under licences `deny.toml` allows:

| Crate | Licence | Why |
|---|---|---|
| `rustls` 0.23 with `aws-lc-rs` (the latter was in the lock file already, for the stream on other hosts) | Apache-2.0 OR ISC OR MIT; ISC AND (Apache-2.0 OR ISC) | TLS |
| `rcgen` 0.14 (already here through `str0m`), with `pem` | MIT OR Apache-2.0; MIT | Makes the service's own certificate |
| `tungstenite` 0.30 | MIT OR Apache-2.0 | WebSocket frames and the request's parser. No TLS and no runtime of its own |
| `subtle` 2.6 (already here) | BSD-3-Clause | Comparison in constant time |

- **Why `aws-lc-rs` and not `ring`**, which is smaller: `rustls` 0.23.48 marks its `ring` provider as deprecated, because it has
  no post-quantum key exchange. The token is part of the traffic, so what somebody records today must stay closed
  later too. With `aws-lc-rs` the first choice of both sides is X25519MLKEM768.
- No async runtime: two threads per connection, at most 64 connections. TLS and frames are worked on in memory, so a client
  that does not read never holds a lock.
- `aws-lc-rs` compiles C, which the macOS check on a Windows computer cannot do. TLS is therefore built for Windows only, as
  the stream is; elsewhere the service refuses to listen beyond loopback. The macOS port removes the condition.

## Consequences

- `lea/1` 1.9 gets `access.list`, `access.add`, `access.remove` and the error kind `not_permitted` (−32013).
- After a restart of the computer nobody answers until something starts the service. A user who needs that starts `luzd` when
  signing in.
- A renewed certificate of the user is read when the service starts again.
- `access.set_network` (added the same day) switches it while the service runs: the old port is closed and its connections end
  before the new one opens; when that fails, the old one is opened again and `settings.json` is not touched. Like all of
  `access.*` it is not there for network clients, so a stolen token cannot open more.
- Tokens with fewer rights came later (ADR 0044).

## Evidence

- `vmm/crates/service/luz-server/tests/network/`: over loopback, with a runtime without VMs — no token, a wrong one, a
  removed one, a foreign and an allowed origin, a foreign host, a token in the address, plain text on the TLS port, a
  certificate that was not pinned, too long a message, a flood, silence before `session.hello`, two clients (pipe and
  network) that see each other's events, refused methods.
- Once by hand, over loopback with TLS, against a test program with the runtime without VMs: Python 3.12 (OpenSSL 3.0, also with its strict
  check) and Node 22 trusted the certificate file by the name `luzarix-emulator`, got the ping after 30 s, and Node's
  `WebSocket` signed in by the subprotocol; without the file it refused the certificate.
- Not tried: two computers, browsers, a certificate of a public authority, Windows' firewall.
