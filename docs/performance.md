# Performance

Performance is a requirement: every change of the VM, an image or graphics comes with a run of the
bench below; a regression above **5 %** against the previous run blocks the change. Results are stored per commit and
compared with the previous run and with the reference — LDPlayer 14 on the same machine.

## Targets of phase A

Stage A1 confirms or corrects them by measurement; after that they are acceptance criteria.

| Metric | Owner PC (i5-9400F, 32 GB) | Weak PC (6 GB, 3 CPU, no GPU) | macOS (Apple Silicon) | How |
|---|---|---|---|---|
| Cold boot to `sys.boot_completed` | ≤ 30 s (NVMe) | ≤ 90 s | ≤ 25 s | From the VM process start (`vm.boot_completed.boot_ms`) |
| Devices at once | 6–8 (`automation`) | 1 (`minimal`) | 3–4 | No swapping |
| Host memory per idle device (2 GB guest) | ≤ 1.2 GB | ≤ 1.2 GB | ≤ 1.1 GB | Private working set after 5 min |
| CPU of an idle device without a stream | ≤ 2 % of one core | ≤ 3 % | ≤ 2 % | Mean over 5 min |
| Stream to Luzarix | 720p30, ≤ 15 % of a core | 720p 15–30 fps, ≤ 35 % | 720p30, ≤ 10 % | Host 2D frame capture + Media Foundation / VideoToolbox |
| App work | Open, scroll, type without stalls | Same, scroll ≥ 20 fps | Same | Reference scenario |
| Proxy | TCP + UDP + DNS through the proxy, 0 leaks | Same | Same | Netstack pcap + leak test |
| Guest clock | Drift ≤ 50 ms per day; ≤ 100 ms 2 s after pause, snapshot or host sleep | Same | Same | Against the host clock |
| Reliability | 24 h without failures; 100 start / stop cycles × 4 devices | 12 h, 50 cycles × 1 | Smoke test | Reliability bench |

After phase B: cold boot ≤ 25 s; a suspended device goes on in ≤ 3 s (ADR 0040); ≤ 900 MB per idle device and
≤ 600 MB per next one; 10–12 devices; stream 720p30 ≤ 5 % of a core; scroll 60 fps; input latency ≤ 40 ms.
Game targets (3DMark Wild Life / GFXBench) are set at stage B7.

## Measured: the pair of 0.1.0

Runtime pack 0.2.20 with image `luz34`, measured on 25–27 December 2026 with `tests/spikes/release/release_numbers.py` on one
computer: Intel i5-9400F (6 processors), GTX 1660, 32 GB, Windows 11 build 26200, Samsung 970 EVO Plus (NVMe, encrypted with
BitLocker). Where nothing else is said, the device has 2 processors, 2 GiB and a screen of 720×1280 (profile `automation`) and
draws on the graphics card (`gpu`). Numbers are medians, the lowest and the highest in brackets. No timed round began at a
processor load of 40 % or more, and one in which other programs brought it above 60 % was made again.

| What | Measured | Rounds | Target |
|---|---|---|---|
| First boot of a new device, from the start of its virtual machine | 25.7 s (24.1–25.9) | 3 | ≤ 30 s: met |
| The same from the call, with the making of its disk | 32.2 s (30.2–37.2) | 3 | |
| Every later boot | 12.3 s (12.2–14.0) | 3 | |
| First boot from the image's prepared disk (ADR 0029) | 13.7 s (13.6–15.8), after 3.5 s (2.5–9.0) for making the device | 3 | |
| Processor of an idle device, 5 to 10 min after its boot | 4.1 % of one core (3.8–6.8) | 3 | ≤ 2 %: **missed** |
| Memory of an idle device (private working set) | 2.4 GiB | 3 | ≤ 1.2 GB: **missed** |
| The same on a computer that runs short of memory (ADR 0039) | 2.0 GiB | 2 | |
| Scrolling Settings | 60 pictures a second, 95 % of them ready within 5 ms (5–6), 0 % janky (0–0.1) | 3 | |
| Opening the list of apps | 60 a second, 95 % within 9 ms (7–10), 0.4 % janky (0–0.5) | 3 | |
| Without a graphics card (`guest-cpu`): scrolling Settings | 51 a second (49–52), 95 % within 38 ms (36–44), 6.2 % janky (6.0–8.8) | 3 | |
| … and opening the list of apps | 40 a second (39–41), 75 % janky (71–81) | 3 | |
| Screens of 90 and 120 Hz, a finger that drags | 89.6 and 119.8 pictures a second | 1 | |
| Putting a device to sleep, waking it (`guest-cpu` only, ADR 0040) | 3.0 s (3.0–3.2), 3.0 s; 750 MiB on the disk | 3 | |
| Stream of the screen at 30 pictures a second while Settings scrolls | 28.2 a second; the service takes 3.1 % (H.264) or 4.4 % (HEVC) of a core | 1 | ≤ 15 %: met |
| … from a picture in the frame ring to WebRTC | 22 ms, 95 % within 30 ms (H.264) | 1 | |
| Disk of a device (4 processors, 4 GiB, profile `testing`) | 2.2 GiB after the first boot, 2.5 GiB after 10 min | 1 | |
| Video memory of that device | at most 265 MiB (home screen, Settings, three apps) | 1 | |
| 60 minutes of work, 27 rounds of a scenario | passed, no app stopped answering or crashed | 1 | |

- **Idle memory.** Android keeps the files it has read as cache, and the device holds them while the computer has memory to spare.
  When it runs short the cache goes back (217 and 249 MiB here); what the apps and Android itself use stays.
- **Janky** is Android's own count (`dumpsys gfxinfo`) of pictures that were not ready in time.
- The boot animation costs nothing: 11.2 s with it, 11.1 s without (3 starts each).
- In 29 of 140 boots the program of the boot animation crashed at its own end (a mutex of AOSP); the boots went on.
- Videos in apps: [ADR 0041](adr/0041-video-decoding.md), "Measured". Android's own decoders play 1080p at 60 pictures a second with
  0.6 to 0.9 processors; the graphics card's decoder needs about twice as much and is therefore off.

### The image `luz35`

The image of the release (ADR 0051: a look of its own, a browser, other apps), with runtime pack 0.2.21, measured on 28 and 29 December
2026 in the same way, but with the images and the devices on a slower disk (Kingston A400, SATA). Smoothness was measured for both images
in turns on the quiet computer, three rounds each, so that everything else met both alike.

| What | `luz35` | `luz34` on the same disk | Rounds |
|---|---|---|---|
| First boot of a new device, from the start of its virtual machine | 26.6 s (26.4–28.1) | 25.0 s | 3; 1 |
| Every later boot | 12.7 s (11.8–12.8) | 12.7 s | 3; 1 |
| First boot from the image's prepared disk | 12.5 s (11.8–12.6), after 8.3 s (4.2–19.8) for making the device | 12.5 s | 3; 1 |
| Scrolling Settings | 95 % of the pictures ready within 5 ms, 0.1 % janky (0–0.2) | within 6 ms, 0 % janky | 3; 3 |
| Opening the list of apps | 95 % within 8 ms, 0.26 % janky (0–0.44) | within 8 ms, 0.26 % janky (0.13–0.52) | 3; 3 |
| Processor of an idle device | 4.3 % of one core | | 1 |
| Memory of an idle device (private working set) | 2.4 GiB | | 1 |
| Disk of a device (4 processors, 4 GiB, profile `testing`) | 2.4 GiB after the first boot, 2.6 GiB after 10 min | | 1 |
| Video memory of that device | at most 223 MiB | | 1 |

The new look costs no smoothness. Everything the table does not name was measured with `luz34` only.

### An idle device, `luz37` and pack 0.2.23

Since [ADR 0054](adr/0054-idle-devices-rest.md) a device nobody uses rests. Measured on 29 December 2026, one device, 5.5 to 6.5 minutes
after its boot, by the cycles of its threads (the tables above add up process times, which show about 0.7 points less):

| What | `luz37` | `luz35` in the same way | Target |
|---|---|---|---|
| Processor of an idle device | 2.2–2.6 % of one core | 4.9 % | ≤ 2 %: **missed** |
| Memory of an idle device (private working set) | 1.55 GiB | 2.36 GiB | ≤ 1.2 GB: **missed** |

## Bench (from stage A1)

`luzvm bench` + `tests/perf/`, on the reference PC and on the weak PC:

| Bench | Measures | From |
|---|---|---|
| `cold_boot` | Process start → `sys.boot_completed` | A1 |
| `snapshot_start` | Start of a suspended device → responsive (`vm.status` `restored.ready_ms`) | A4 |
| `idle_5min` | Host CPU, private working set, exits per second | A1 |
| `scroll` | Frame rate of the reference list scroll | A4 |
| `render_3d` | Software 3D now; GPU path at B6 | A4 |
| `video` | Guest video playback, dropped frames | A4 |
| `devices_10` | 10 `automation` devices: memory, CPU, boot time | A4 |
| `input_latency` | `input.touch` → frame change | A4 |
| `clock_drift` | Drift per day; after pause / snapshot / host sleep | A4 |
| `exit_cost` | Cost of a vCPU exit round trip (also `whp.performance` of the readiness check) | A1 |

## Where a boot's time goes

Read from the console and the log of the quickest first boot of a development device (2 vCPU, 2 GiB, mode `gpu`, 18 December 2026,
37.5 s from the start to `boot_completed`); four others of those days took up to 39 s and look the same.

| Part | Time | Whose |
|---|---|---|
| Assembling `os_disk.img` from the image | 4.6 s | First start only |
| The services of the host, crosvm, the first line of the kernel | 1.8 s | |
| Kernel, first stage, SELinux policy | 2.9 s | 0.6 s of it modules, 0.8 s compiling the policy in the guest: images built since 24 December bring a compiled one that fits (`rom/pipeline/luzrom/sepolicy.py`); not measured yet |
| Services up to the boot animation | 6.7 s | |
| `cppreopts`: Android copies its compiled system apps | 5.8 s | First boot only |
| Compiling apps without compiled code | 5.2 s | First boot only |
| The rest of `system_server` and the launcher | 8.3 s | |
| Waiting for the boot animation to end its round | 2.2 s | Every boot |

- What happens at the first boot only is what `images.prepare` does once for all devices of an image (ADR 0029).
- **The serial console** is not in the table because it lies across it: 525 KiB until `boot_completed` at 7.3 to 8 µs per byte are 4 s of
  processor time, with everybody who writes to the kernel's log waiting for them. A third of it, 191 KiB, was the kernel's record of the system
  call behind every SELinux denial (`audit=1`). The runtime leaves that word out of the kernel's command line now, and crosvm hands the
  console's bytes to their pipe in pieces (patch 0024).

## Micro-benchmarks (`vmm/benches`, criterion)

Hot paths of the VMM, run with `cargo bench -p luz-benches` (release, fat LTO).

| Bench | Baseline (reference PC, 2026-11-29) |
|---|---|
| `lvmp_decode/input.touch x10` | 8.6 µs |
| `lvmp_decode/vm.status` | 0.71 µs |
| vCPU exit dispatch, virtqueue pop / push, capture copy | added with their crates (A4) |

## Rules

1. Results go to `tests/perf/results/<commit>.json` (machine, profile, metric, value, unit); the bench compares with
   the previous result on the same machine and fails on a regression above 5 %.
2. A measurement records the machine state: other load, power plan, HVCI on or off (conflict register row 7).
3. LDPlayer 14 reference runs are repeated when the machine or Windows build changes.
4. Backend `vm` (Google's emulator) is measured once before its deletion, for the report only.
