# 0027 — The device runtime in Rust: `luzvm run`

- Status: accepted (stage A4, WU-A4-06)
- Date: 2026-12-23; `luzrt` left the tree on 2026-12-25, after 60 minutes of stability and the engine's live cycle

## Context

Every device runs in the interim runtime `luzrt` (Python, ~5.7k lines in `host/runtime/luzrt`): it assembles the
device, starts the host services and crosvm, serves LVMP 1.10 and exits with the VM. ADR 0010 and plan decision 47:
the public release needs no Python. `luzd` already reaches the runtime only through the `Runtime` trait
(`luz-runner`), and the LVMP types exist in Rust (`luz-control`), so the runtime can be replaced without clients
noticing.

## Decision

- **The `luzvm` binary is the device runtime.** Subcommands: `luzvm run <device.json>` (one process per device, the
  role of `python -m luzrt.main`), `luzvm clone <source dir> <target dir>`, `luzvm graphics check --crosvm <exe>
  --cache <dir> [--refresh]` (a `HostGpu` as JSON on stdout), `luzvm gpu-probe <gfxstream backend> <gpu index>`
  (the child process of the functional GPU check), `luzvm probe`, `luzvm --version`. crosvm with the Luzarix
  patches stays the VM process; the runtime pack's file role `luzvm` keeps naming that VM process.
- **Contracts do not change:** `device.json` (`luz-runner/src/spec.rs`), LVMP 1.10 on
  `\\.\pipe\luzarix-vm-<uuid>`, the pipe names of the board's channels, the files of a device folder
  (`network.json`, `battery.json`, `sensors.json`, `location.json`, `boot.json`, `wallpaper.json`, `exit.json`,
  `serial.log`, `crosvm.log`, `modem.log`, `tombstones/`) and the service cache `graphics.json`. The runtime's own
  log and error output are `runtime.jsonl` and `runtime.err`; readers also accept `luzrt.jsonl` / `luzrt.err` of
  folders made before.
- **`luzvm` ships with the programs**, next to `luzd.exe` and `luzctl.exe` (the Manager's installer): it is our
  code and versioned with the service. The runtime pack keeps the third-party binaries (crosvm, gfxstream,
  luz-net, SwiftShader, libslirp).
- **`luzd` picks the runtime:** `luzvm` when `luzvm.exe` is next to `luzd.exe` or named by the setting
  `runtime_exe`; `luzrt` only as a development fallback while it exists. `service.info` names the runtime.
  `luzrt` leaves the tree once `luzvm` passes the 60-minute stability check and the engine's real-VM cycle.
- **Code layout** (ranks of `vmm/code-rules.toml`):
  - `luz-control` `server`: the LVMP server core — `session.hello` negotiation, envelope, the request-id cache
    (256 ids, 10 minutes), dispatch by method, event subscriptions, notifications, the named-pipe transport.
  - `luz-signals` (services): pure models — motion, battery charge, places, the network choice (`network.json`,
    operators), network-condition presets.
  - `luz-hal-host` (services): host ends of the guest HALs — modem simulator with SMS PDUs, GNSS, sensors, battery.
  - `luz-agent` (services): the `luzarix-agent` link (key on hvc13, HMAC session over host-initiated vsock 9900),
    health watcher, input-method setup, screen keeper, render rate, applying network conditions.
  - `luz-time` (services): the time keeper.
  - `luz-links` (services): host ends of the board's other channels — virtio-input touch and keyboard, the ADB
    bridge, the vsock sinks (lights, tombstones), the `luz-net` child process.
  - `luz-graphics` (services): the graphics choice of ADR 0018 — host GPUs, the functional check, kept results.
  - `luz-device` (service): one running device — spec, assembly (OS disk, initrd, bootconfig, kernel command
    line), wallpaper, crosvm command line and process, console, boot progress, exit file, clone, and the LVMP
    handlers over the services.
  - Unsafe code (Vulkan enumeration, loading the gfxstream backend for the probe, process priority) lives only in
    `luz-platform`.
- **Data files** of the runtime (`operators.json`, `nationwide.json`, `gpu_drivers.json`, `iccprofile.xml`, the
  NOTICE files) are compiled into `luzvm`.
- **Tests:** Rust unit tests carry over the cases of the Python unit tests; LVMP contract tests (Python, a
  development tool) drive a real `luzvm`. Python stays a development tool (tests, spikes, the image pipeline), never a
  requirement on a user's PC.

## Consequences

- No Python on users' PCs; one more binary in the Manager's installer.
- The A4 figures (boot time, idle CPU, frame ring, stream latency, network throughput) are measured again on `luzvm`;
  a regression above 5 % blocks the switch (`docs/performance.md`).
- `tests/runtime/*.py` that import `luzrt` modules go away with `luzrt`.
