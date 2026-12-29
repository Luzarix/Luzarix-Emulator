# 0010 — A public emulator: the `luzd` service with a local API, every program a client, open source under Apache-2.0

- Status: accepted (owner, 2026-12-02); where images are downloaded from: changed by ADR 0026 (GitHub releases)
- Date: 2026-12-02

## Context

The emulator was built for one client, the Luzarix Workflow Builder engine. The owner will publish it on GitHub as a
separate product (working repository name `Luzarix-Emulator`): users download the manager from the releases; a CLI and
libraries follow. Publishing serves the Luzarix brand: traffic, reputation among developers. A recent Android on
Windows with a scriptable API, open and free, is missing today: Cuttlefish does not run on Windows, Google's Android
Emulator is built for Android Studio, the popular consumer emulators are closed.

Today two programs keep their own device libraries and start the runtime themselves: the manager
(the Emulator Manager, then a separate program, devices in `<data>/devices/<id>/manager.json`, ADB ports 7100–7299) and the engine
(`lvb_backend.py`, its `InstanceStore`). They cannot see each other's devices and could take the same port. The
runtime is `luzrt` in Python, which a public release cannot require.

## Decision

### One service, every program a client

```
clients   Luzarix Emulator Manager · luzctl · client libraries (Rust, Python, TypeScript) · Workflow Builder engine · anyone
             │  API lea/1: JSON-RPC 2.0 lines; named pipe (Windows) / Unix socket (macOS); WebSocket only when enabled
service   luzd: library of devices, images, settings, ADB ports; launcher and supervisor; device calls → LVMP; streams
             │  per device: LVMP pipe (lvmp/1), frame rings (lfr/1)
VM        luzrt today (Python) → LVMP server in Rust (luzvm) before the first public release; crosvm fork (ADR 0001)
```

- **`luzd`** (binary `vmm/bins/luzd`) is the only owner of devices and images. One service per user, no administrator
  rights; a client starts it when it is not running (as `adb` starts its server). It exits after a quiet period with
  no running devices and no connected clients.
- **API `lea/1`** ("Luzarix Emulator API"), contract `docs/api.md` + `docs/api.schema.json` generated from the crate
  `luz-api`, versioned like LVMP (`session.hello` with the versions a client speaks; a new minor adds, a change
  needs a new major and an ADR). Groups:
  - `session.hello`; `service.info`, `service.shutdown`;
  - `images.list | info | import | delete` (later `images.pull` from our catalog);
  - `devices.list | get | create | update | delete | clone | start | stop | kill`; events `device.state`,
    `device.boot_progress`, `device.removed`;
  - `device.call` — any LVMP method of a running device (input, sensors, GNSS, modem, battery, `display.frames`,
    screenshots, …) with its events forwarded: LVMP stays the one contract of device control, the API does not copy it;
  - `device.endpoint` — the device's own LVMP pipe for a client that needs the lowest latency;
  - `stream.start | stop` — the device's screen encoded on the host and sent to a server the client names, in a
    standard protocol that common servers receive (WebRTC WHIP or SRT — picked by a spike in WU-A4-03).
- **Local frames** never pass through the service: `display.frames` names the shared-memory rings and the client maps
  them itself (ADR 0006).
- **Devices run under the service**, not under a client: closing the manager does not stop the engine's devices. A
  device records the client that created it and its labels; stopping or deleting a running device of another client
  needs `force` and that client gets the event. The manager stops the devices it started when it exits (setting, on by
  default — today's behaviour).
- **One installation per user.** The Workflow Builder installs and updates the public Luzarix Emulator (same files,
  same place) instead of a private copy; `session.hello` covers version differences.
- **No Python in the public release.** Until the LVMP server in Rust replaces `luzrt` (WU-A4-06), `luzd` launches
  `luzrt` behind a runtime trait; clients do not notice the switch.

### Security of the local API

- By default only the user's own pipe or socket, with an explicit access list for that user alone (the per-device
  LVMP pipes get the same; their default Windows access list lets every account read them).
- Network access (WebSocket over TCP) is off until the user enables it (manager setting or `luzd --listen`): a random
  token is required; addresses other than loopback require TLS.
- Nothing is sent anywhere unless a client asks: no telemetry; a stream goes only to the server named in the call.
- Images from our catalog come with a signed manifest and SHA-256; imported images are marked user-supplied.

### Open source

- **One public repository** for the VMM work (crosvm patches), the board, the contracts, `luzd`, `luzctl`, the client
  libraries, the manager (moves to `apps/manager/` when it becomes a client), the image pipeline, the overlays, the
  agent, tests and CI.
- **Licences.** Our code: **Apache-2.0** (patent grant, the licence of AOSP). Patches to crosvm: BSD-3-Clause, crosvm's
  own licence, so they can be offered upstream. Kernel config fragments and kernel patches: GPL-2.0-only, with the kernel
  sources published next to each image. Third-party notices in `NOTICE` and a generated list of dependencies.
  Contributions under the DCO (`Signed-off-by`), no CLA: our private additions are separate code, not relicensed
  contributions.
- **Name and brand.** Apache-2.0 grants no rights to trademarks (its section 6): the name Luzarix, the logo, the wallpapers and
  the icons stay Luzarix's (all rights reserved, `TRADEMARKS.md`; forks rename). Builds from source without the brand
  assets use neutral ones.
- **Never public:** signing keys; the Workflow Builder integration and Luzarix-only features; the
  internal planning documents; the owner's personal data (e-mail addresses, local paths). A Luzarix-only feature
  lives in the engine as a client, or — when it needs the service's insides — behind a documented extension interface
  of the public API, never behind a hidden switch.
- **Never in the repository or the releases:** Google's apps (GMS), proprietary binaries of other vendors
  (`libhoudini`, `libndk_translation`), real devices' fingerprints (ADR 0009); images (a file in git is limited to
  100 MB) — official images, signed with our keys, are downloaded from Luzarix's server; GitHub releases carry the
  programs (up to 2 GiB per file).
- **GitHub's rules.** Positioning: development, testing and automation of Android apps — never multi-accounting,
  anti-detection or evasion of bans (ADR 0009); no bought or automated stars and activity. Naming: "Luzarix
  Emulator — runs Android (AOSP) system images, compatible with Cuttlefish images"; "Android" is never part of the
  product's name or logo.

## Consequences

- From now on every feature is **API first**: the contract (`lea/1` or LVMP) and its schema, then `luzctl`, then the
  manager's UI; the engine uses the same API. WU-M-04 (Google services layer) and WU-M-05 (Import image) are built as
  `images.*` / `devices.*` features, the manager is their UI.
- New crates in the `vmm` workspace above `control`: `luz-api` (types and schema), `luz-api-client`, the service's
  library, launcher and server; new groups in `vmm/code-rules.toml` (ranks between `control` and `bins`).
- The manager loses its own library, launcher and supervisor (they move into `luzd`) and shows every device of the
  user, the engine's included. The engine's `lvb_backend.py` calls the API instead of starting `luzrt`; its
  `InstanceStore` keeps only the engine's own fields.
- The work gets two tracks: the service with its API, CLI and clients, and the public repository (at the end of
  phase A).
- Before publishing: a fresh history under an identity the owner chooses; scans for secrets and personal data (the
  crosvm patch headers carried an e-mail address); no links to private documents; the agent notes become a
  contributor guide (done: ADR 0025).
- Signing: unsigned installers make SmartScreen warn. The plan's "no certificates" stands; at publication the owner
  decides on signing (free code signing for open-source projects exists, e.g. the SignPath Foundation).
- ADR 0009 is unchanged; this record adds the public side.
