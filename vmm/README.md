# luzvm — Rust workspace

The VMM, its devices, the board, the LVMP server, the `luzd` service with its API `lea/1`, and the `luzctl` CLI. Code rules: [`../docs/code-rules.md`](../docs/code-rules.md) and ADR 0000.

```
crates/
├── platform/    luz-platform, luz-diag                          (unsafe allowed)
├── hypervisor/  luz-hypervisor (traits), -whp (Windows), -hvf (macOS)   (unsafe allowed)
├── memory/      luz-memory, luz-snapshot                        (unsafe allowed)
├── bus/         luz-bus, luz-virtio
├── devices/     luz-dev-<name>: blk, net, input, vsock, console, rng, balloon, rtc, vmgenid, pvpanic, gpu, snd
├── storage/     luz-disk
├── board/       luz-board, luz-loader, luz-config
├── services/    luz-hal-host, luz-signals, luz-time
├── media/       luz-capture, luz-frames
├── control/     luz-control (LVMP server), luz-probe
├── api/         luz-api (lea/1 types and schema), luz-api-client
└── service/     luz-library, luz-runner, luz-server (the luzd service)
bins/            luzvm (VM process), luzd (service), luzctl (CLI)
```

- Dependencies go only down the layers: platform → hypervisor, memory → bus, storage → devices, services, media →
  board → control → api → service → bins. Device crates never depend on each other; only the bins pick a hypervisor backend.
- Crates outside platform / hypervisor / memory start with `#![forbid(unsafe_code)]`.
- `luz-hypervisor-whp` compiles only on Windows, `luz-hypervisor-hvf` only on macOS; both are empty elsewhere.

## Commands

```
cargo build --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo check --workspace --target aarch64-apple-darwin
```

Build output: `vmm/target`, or the folder of `CARGO_TARGET_DIR` / an own `vmm/.cargo/config.toml` (not tracked;
[`docs/building.md`](../docs/building.md)). Toolchain: `rust-toolchain.toml`.
