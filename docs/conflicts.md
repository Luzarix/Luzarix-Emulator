# Conflict register (Windows base)

What can go wrong on a real user's machine and how we keep it from happening. Every work unit names
the rows it must keep passing (`Conflicts:` in its task). Each row gets its own test; all of them run at
stage A8 and after every change that touches the row.

| # | Risk | Prevention | Test (location, stage) |
|---|---|---|---|
| 1 | Cyrillic and other non-ASCII letters in the profile path (`C:\Users\Иван\…`), paths over 260 characters | Wide (UTF-16) Windows APIs only; `\\?\` prefix for long paths (`luz-platform`) | `tests/conflicts/test_unicode_paths.py`: device folder under a Cyrillic profile and a path > 260 characters; readiness fixture `cyrillic-profile-path` — A4 |
| 2 | Firewall prompt when ports open | No listening ports: LVMP over a named pipe, everything else on `127.0.0.1`; only the user switches the API's network access on (ADR 0031) | `tests/conflicts/test_no_listening_ports.py`: no socket bound outside loopback during a full device run — A4 |
| 3 | Another emulator's ADB (LDPlayer, MuMu, …) restarts the shared ADB server | Own ADB server port, never the default 5037 | `tests/conflicts/test_foreign_adb.py`: kill and restart a foreign ADB server while our device runs — A6 |
| 4 | Busy ports, overlapping ranges | Allocation with a bind check; our own ADB range | `tests/conflicts/test_ports_taken.py`: pre-occupied ports — A4 |
| 5 | VirtualBox / VMware / LDPlayer running at the same time | WHP allows several partitions; old hypervisors get a readiness warning | `tests/conflicts/test_parallel_hypervisors.py` on the reference PC with LDPlayer 14 running — A8 |
| 6 | Hyper-V off, `hypervisorlaunchtype off` | Readiness check | Readiness fixtures `features-disabled`, `hypervisor-launch-off` (the engine's readiness tests) — A2 |
| 7 | Memory Integrity (HVCI) slows the VM | Measured; advice in the readiness report | Bench with HVCI on and off (`docs/performance.md`) — A8 |
| 8 | Antivirus blocks unsigned `luzvm` or locks device disks | No packers; VirusTotal in CI; clear error with an exclusion hint | Device run with default Microsoft Defender; CI VirusTotal step — A6 |
| 9 | Hybrid laptop (iGPU + dGPU), old driver, no Vulkan | Discrete GPU chosen through DXGI; known-bad driver list; fallback paths | Readiness fixture `old-gpu-driver`; GPU matrix as available — B6 |
| 10 | Display scaling (DPI) | DPI-aware direct-output window | Window at 100 / 150 / 200 % — B6 |
| 11 | Host sleep or hibernation while devices run | Power notifications → pause; after resume `vm.time.sync` | `tests/conflicts/test_host_sleep.py`: sleep cycle, clock within 100 ms after 2 s — A4 |
| 12 | Windows Update restarts the machine with running VMs | Clean stop on `WM_QUERYENDSESSION`, snapshot on stop | `tests/conflicts/test_session_end.py`: simulated end of session — A6 |
| 13 | Disk fills up | Free-space check before start and while running; soft pause | `tests/conflicts/test_disk_full.py`: nearly full volume (VHD) — A8 |
| 14 | Parallel starts, races | Per-device lock; `ResourcePool` queue | `tests/conflicts/test_parallel_starts.py`: 10 starts at once — A6 |
| 15 | VM process crash | Job Object; log and dump collected; clear UI error | `tests/conflicts/test_vm_kill.py`: `kill -9` of `luzvm` — A4 |
| 16 | Two processes open one disk | Exclusive lock on the disk file | `tests/conflicts/test_double_start.py`: second start of the same device — A4 |
| 17 | Snapshot from another VM version | Format number, the machine compared member by member, a clear reason; a suspended device boots instead (`docs/snapshot.md`, ADR 0040) | `vmm/crates/memory/luz-snapshot/src/` (`machine.rs`, `folders_tests.rs`), `vmm/crates/service/luz-device/tests/run/saved_cases.rs` |
| 18 | Pack update while devices run | Update only stopped devices; old version until restart (`docs/packs.md`) | `tests/conflicts/test_pack_update.py`: update during a run — A6 |
| 19 | Clock drift | Clock policy (`luz-time`: agent sync, Hyper-V reference time) | `tests/perf/clock_drift`: ≤ 50 ms per day; ≤ 100 ms after pause / snapshot / sleep — A4 |
| 20 | Two clients stop or delete the same device | Another client's device needs `force` (ADR 0011); a second stop waits for the first; a call on a deleted device gets `not_found`; both clients see the events with `by` | `vmm/crates/service/luz-server/tests/lifecycle.rs`: `force_required`, events seen by the other client — API track |
| 21 | The service restarts while devices run | Runtimes are detached processes; `run.json` per running device; a new `luzd` adopts them by process and endpoint and never kills them | `tests/spikes/api/luzd_session.py`: `luzd` killed during a run, the next one adopts the device and its LVMP works (2026-12-03) |
| 22 | The manager and the engine start the service at the same time | The first pipe instance wins (`FILE_FLAG_FIRST_PIPE_INSTANCE`), the second `luzd` exits; clients retry the endpoint for 10 s | `vmm/crates/platform/luz-platform/tests/pipe.rs`: `a_second_server_is_refused` — API track |
