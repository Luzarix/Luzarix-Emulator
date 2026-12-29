# 0001 — VM base: fork of crosvm

- Status: accepted (owner, 2026-12-02; proposed 2026-11-30). The weak-PC run moves to stage A8, the LDPlayer reference was dropped by the owner (2026-12-01).
- Date: 2026-11-30

## Context

The VM base is either a fork of crosvm (hypothesis: native VM of Cuttlefish images, gfxstream / rutabaga,
vsock, Windows code with WHPX that upstream does not test) or an own VMM on rust-vmm crates with devices taken from
crosvm. The choice is made by measurement in stage A1 (gate G1).

## Decision

**Fork crosvm** as the base of `luzvm`, embedded along our crate boundaries (ADR 0000): crosvm crates (devices,
rutabaga, disk, vm_memory, hypervisor/whpx) are used as libraries; our code lives in our crates; rebase on upstream
monthly. The WHP backend gets our fixes and the Hyper-V enlightenments the guest clock needs; HVF is added after the patterns of
libkrun (stage A7).

## Evidence (reference PC, i5-9400F, Windows 11 Pro 26200, 2026-11-29 / 30)

| Measurement | Result |
|---|---|
| Build of crosvm `4cfcb4055c62` for `x86_64-pc-windows-msvc` with `whpx` | 3.3 min, 0 errors |
| Android 17 `aosp_cf_x86_64_only_phone` build 16968706 (kernel 6.12 GKI) on WHPX, direct boot | `sys.boot_completed` reached |
| Cold boot, first boot (formats userdata) | 36.6 s (kernel clock) |
| Cold boot, next boots | 22.5 s and 23.6 s to `sys.boot_completed` from process start (target ≤ 30 s) |
| Own WHP probe (`luzvm probe`): exit round trip | 4.3–4.7 µs |
| Idle host CPU / memory | see `docs/reports/a1-measurements.md` |

Fixes needed to get there (all small, `host/crosvm/README.md`): broker mode for disks, network left out (slirp
vhost-user crash), virtio-input busy loop on a closed pipe (patch 0001), vsock `--host-guid`, plus host-side stand-ins
for the lights and sensors services that system_server waits for.

## Work the fork must carry (from the spike)

1. Hyper-V enlightenments on WHPX: reference TSC page and synthetic timers (none today: `HYPERCALL MSR not available`).
2. Host-initiated vsock connections on Windows (not implemented upstream, `TODO(b/237811512)`) — needed for ADB.
3. Our network: virtio-net to the own netstack instead of slirp.
4. Doorbell (exitless) notifications: a plain exit costs ~4.5 µs.
5. virtio-gpu 2D `ResourceFlush` errors; capture of the 2D scanout for the stream.
6. Cuttlefish host services ported or reimplemented (`docs/cuttlefish-host-services.md`).

## Consequences

- Stage A4 builds on a working Android boot instead of starting from an empty VMM; the own-VMM spike (WU-A1-06) is not
  needed.
- crosvm is BSD-3-Clause: allowed by `deny.toml`; our patches stay in `host/crosvm/patches` until the fork repository
  exists. Upstream sync costs a monthly rebase.
- crosvm's multi-process broker on Windows (several processes per device) is kept for now; whether `luzvm` runs as one
  process is decided in A4 by measurement (memory per device).

## Acceptance (2026-12-02)

The owner's goals for the base: optimisation first, no limits on changing the kernel and the emulated hardware, real
Google services possible (ADR 0009). Research of the alternatives (stage A1 file, 2026-12-02):

- Google runs Android on Windows the same way: Google Play Games on PC ships `crosvm.exe` on Windows Hypervisor Platform
  with gfxstream and ANGLE for graphics — the stack this fork follows (graphics: stage B6).
- Upstream builds the WHPX backend but does not test it: Windows quality is ours to carry (patches 0001–0009 so far).
- Rejected: an own VMM from scratch (months to reach crosvm's devices, no gain), QEMU / the Android Emulator (excluded by
  the owner; GPL; Google's images with Play are licensed for testing only), VirtualBox (GPL, kernel driver, Hyper-V
  conflicts), Hyper-V compute service as in WSA (closed device model; WSA ended in 2025).

Done since the proposal: host-initiated vsock (item 2, patch 0003), capture of the 2D scanout (item 5, patch 0009,
ADR 0006).
