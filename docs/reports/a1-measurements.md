# A1 measurements (in progress)

Owner PC: i5-9400F (6 cores), 32 GB RAM, GTX 1660, Windows 11 Pro 26200, NVMe C:. Image: Android 17
`aosp_cf_x86_64_only_phone-userdebug` build 16968706, kernel 6.12.74 GKI. VM: crosvm `4cfcb4055c62` + patch 0001 (0001–0005 from the ADB / input rows on),
`run-mp`, WHPX, 2 vCPU, 2048 MiB, 2D GPU (guest SwiftShader / ANGLE), no network, profile like `minimal`.
Scripts: `tests/spikes/a1-crosvm/` (`run2.sh`, `measure_session.py`). Raw logs stay in `<dev root>/spike/` (ADR 0025).

| Metric | Value | Target | Verdict |
|---|---|---|---|
| WHP probe, partition + 1 vCPU | 1.4 ms, no admin | — | ok |
| WHP exit round trip | 4.3–4.7 µs | — | exitless doorbells needed (ADR 0001) |
| First boot to `sys.boot_completed` | 36.6 s (kernel clock; formats userdata) | — | — |
| Next boots to `sys.boot_completed` | 22.5 s, 22.6 s, 23.6 s (from process start) | ≤ 30 s | **met** |
| Host CPU, idle 5 min after boot, all crosvm processes | 6.9–7.2 % of one core | ≤ 2 % | not met — guest not idle (see below) |
| Guest CPU at the same time (`top`) | 4 % user + 4 % sys of 200 %, loadavg 0.11 | — | crash-looping services |
| Host memory, VM process | working set 2067 MiB, private 81 MiB; GPU process working set 832 MiB | ≤ 1.2 GB private working set | not met — guest RAM fully used as page cache (MemFree 165 MB of 2 GB) |
| Guest clock offset after boot | −0.135 s | ≤ 0.1 s 2 s after events | not met — needs `vm.time.sync` at boot (agent) |
| Clock drift (no correction) | +119 ms in 56 min ≈ **3.1 s / day** (offset 313 → 432 ms, 300 s samples, console round trip ±30 ms; 2 of 12 samples lost) | ≤ 50 ms / day | not met raw — no reference TSC page / synthetic timers on WHPX (defect 4); the planned 10-minute agent sync keeps it ≤ 21 ms between syncs; A4: enlightenments or kvm-clock-like pvclock |
| ADB | works over host-initiated vsock (patch 0003) and the runtime's loopback bridge; `adb push` 24 MB at 43.5 MB/s after patch 0005 | works | **met** (spike) |
| Input | touches through the board's virtio-input touchscreen with pressure and contact size (patches 0002, 0004); LVMP swipe unlocks the screen | hardware path | **met** (spike) |
| Network | not measured (left out of the spike) | — | A4 (own netstack) |
| ARM64 code through Digitalis (`berberis_program_runner_arm64`, bundle `android17-2026-11-23-5d66dd11`) | sieve 1.56×, hash loop 1.94×, float matmul 1.97× slower than the same code built for x86_64 (928 / 1213 / 85 ms native) | — (usable for ARM64-only apps) | **works**; image already lists `arm64-v8a` in `ro.product.cpu.abilist`; APK through the native bridge in A3 |
| Engine cycle on backend `lvb` (DevicesManager) | start 45 s (boot 33 s), sensor through LVMP, stop 6 s, nothing left | — | ok |

## Why the idle target is missed

- Services restarting in a loop because their host side is missing: `vendor.ril-daemon` (no modem simulator),
  `vendor.threadnetwork_hal` / `ot-daemon`, Bluetooth (disabled by hand in the session), UWB. Phase A fix: overlay
  disables the unsupported HALs (A3), modem simulator (A5).
- No Hyper-V enlightenments: the guest uses the emulated LAPIC timer path instead of synthetic timers (A4).
- virtio-gpu 2D `ResourceFlush` errors every few seconds.

## Why the memory target is missed

The guest uses all free RAM as page cache, and nothing returns it to the host: balloon with free page reporting is
stage B1 in the plan. Proposal for G1: correct the phase A target to "≤ guest RAM + 150 MiB" and keep 1.2 GB as the
target after B1. Decided with the owner at G1.

## Still to measure in A1

The weak PC (WU-A1-08), LDPlayer 14 reference (WU-A1-09); an ARM64-only APK through the native bridge (A3).
