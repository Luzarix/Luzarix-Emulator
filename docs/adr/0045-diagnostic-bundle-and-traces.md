# 0045 — The diagnostic bundle and traces (lea/1 1.9, LVMP 1.12)

- Status: accepted
- Date: 2026-12-24

## Context

A device's folder already holds what an analysis needs: the logs of the runtime, of crosvm, of the guest's kernel and
Android, tombstones, the reason of an end (ADR 0021) and, after a crash of crosvm, its place and a minidump. But they lie
in a folder of the service, some with proxy addresses in them, and a person who reports a problem would have to find them.
`docs/diagnostics.md` described `luzctl diag` before the service existed. What a device does between two log lines — which
thread runs, which frame came late — nothing shows.

## Decision

### The bundle

- **lea/1 `devices.diagnose`** `{device, trace?, memory?}` → `{path, size_bytes, files: [{name, size_bytes}], left_out: [{name, reason}]}`.
  The **service** makes it, for a running and for a stopped device, as `diagnostics/<device name>-<time>.zip` in its data
  folder, written beside and renamed at the end. The last 10 bundles are kept. The caller never names a path (ADR 0031: an
  API over the network must not write where it wants); `luzctl device <d> diagnose --out <folder>` copies the file.
- **What is in it:** `versions.json` (service, API, pack, image, Windows build, processor, graphics card and driver),
  `host.json` (`host.check`), `config.json`, `state.json` (`DeviceInfo`, and what a running device answers about its health, network and
  statistics), `logs/` (the last 8 MiB of each log, whole lines), `crash/` (`exit.json`, `crosvm-crash.log`, the newest minidump up to
  64 MiB), `tombstones/` (the newest 10, as text), `failed/<time>/` (the same files of the last three failed runs, ADR 0046; absent when
  there is none), `trace/` when asked for, `manifest.json` with sizes and SHA-256.
- **What is never in it:** disks, memory, snapshots, keys, tokens, the clipboard, screenshots. Passwords and addresses of a proxy,
  bearer tokens and the user's folder name are replaced before a line is written (`***`, `%USERPROFILE%`) by one module, which has
  a test per kind; so is the phone number of the SIM. `modem.log` is left out whole: it holds numbers and messages. A minidump is
  memory of a process: it is named in `left_out` unless `memory: true` is given.
- Nothing the device fails to do keeps the bundle from being made: a trace that cannot be recorded, a log that cannot be read is named
  in `left_out` with the reason. A device that does not answer is a reason to ask for a bundle.
- `files` says what went in, so that a client can show it **before** anybody sends the file anywhere. Nothing is sent by us.
- Rights (ADR 0044): `manage`, and over the network never: the answer is a path of this computer.

### Traces

- **LVMP `agent.trace`** `{duration_ms, categories?}` → Android's own `perfetto` in the guest, started by `luzarix-agent`, 1 to 60 s, at
  most 64 MiB in a ring. The runtime fetches the result in parts of 256 KiB and writes it into the device's folder, where the newest
  three recordings stay; the answer has their paths, so the method is refused over the network. All of it goes in short calls
  (`trace.begin`, `trace.state`, `trace.read`, `trace.end`) over the session every service shares: none of them
  holds it for longer than a part takes. A recording nobody asks for during 30 s is ended by the
  agent.
  Opens in `ui.perfetto.dev` or any other reader. The categories are named by us (`graphics`, `input`, `scheduling`, `memory`,
  `binder`), not perfetto's configuration text: one word gives a useful trace, and a client cannot make the guest record
  what we have not thought about.
- `devices.diagnose` with `trace: {duration_ms}` records one and puts it in.
- The host's side of the same seconds (frames published, processor time and memory of the device's processes, once every 100 ms) goes
  beside it as `host.jsonl` with the guest's boot time, so that both can be laid over each other. Exits and queue lengths are not in it: the VMM
  does not count them today (`vm.stats` leaves them out), and counting them for a trace alone would change what is measured.
- perfetto's own source of input events is not used: it records what is typed.

### The kernel's debugger: not now

- The idea, for those who build their own kernel or image: `kernel.debugger_port` in the configuration makes crosvm listen for `gdb` on
  `127.0.0.1` only, and the guest runs with one vCPU stopped at its first instruction until a debugger comes.
- crosvm has a gdb stub for KVM. What WHPX lacks (leaving the guest at #DB and #BP, single step, hardware breakpoints, a stopped vCPU that
  answers questions) is a patch of about 365 lines by an estimate from the sources; nobody has tried it on WHPX. Only a few people need it,
  and a patch of that size in the way of every vCPU exit has a price for all. The member is not in the contract; it can be added in a
  later minor version.

## Consequences

- A report of a problem is one file, whose contents its sender has seen.
- An analysis no longer depends on the folder layout: the bundle is made by the code that writes the files.
- `docs/diagnostics.md` describes the bundle as it is.
