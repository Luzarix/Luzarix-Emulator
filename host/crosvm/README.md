# crosvm on Windows (stage A1 spike)

The VM base (ADR 0001). Pinned: `https://chromium.googlesource.com/crosvm/crosvm`
commit `4cfcb4055c6227cfbe57d7002858de58524ba02f` (2026-11-25), its own toolchain 1.88.0.
Working copy: `<dev root>/src/crosvm` (ADR 0025; on NTFS: the tree has symlinks).

## Build

`build.ps1` builds `crosvm.exe` of the runtime pack: every feature a device uses, gfxstream and libslirp from their
recipes, no folder of the building computer in the program. By hand, without accelerated graphics:

```
$env:PROTOC = "$devRoot\tools\protoc\bin\protoc.exe"       # protoc 21.12, SHA-256 checked
$env:CARGO_TARGET_DIR = "$devRoot\cargo-target-crosvm"     # $devRoot: the dev root (ADR 0025)
cargo build --release --no-default-features --features "android-sparse,audio,balloon,crash_report,gpu,haxm,stats,vulkan_display,pvclock,whpx,qcow,net,slirp"
```

`tools/install-deps.ps1` is **not** used: it reinstalls rustup and edits the user PATH. Full `all-msvc64,whpx`
also builds (3.3 min, 0 errors). `net` / `slirp` came back with patch 0006 (defect 2 below) for the interim network
of the runtime until the own netstack (A4); the build copies `libslirp-0.dll` next to `crosvm.exe`.

Apply the patches of `patches/` in order with `git apply` (0001 input spin, 0002 external input source, 0003
host-initiated vsock, 0004 Luzarix touchscreen with pressure / contact size and Luzarix keyboard with phone keys, 0005 vsock packet
size for Linux guests, 0006 vhost-user net queue restart, 0007 goldfish battery on Windows with its state from
the host over the `LUZ_BATTERY_PIPE` named pipe, 0008 vsock guest data never dropped: a connection's queue is
bounded by the guest's credit, not by 256 packets, 0009 frame ring display: with `LUZ_FRAME_RING` the scanout
frames go into shared-memory rings `lfr/1` (`docs/frames.md`, ADR 0006) instead of a window, and the guest display
keeps its portrait size (defect 13), 0010 Hyper-V enlightenments on WHPX: the partition gets the synthetic
processor features the host offers (hypercall page, reference TSC page, SynIC, direct synthetic timers, hypercalls
for TLB flush and IPIs, enlightened APIC) and WHPX answers CPUID 0x40000000–0x40000006 itself, crosvm adds only
`HV_ACCESS_TSC_INVARIANT`; `LUZ_WHPX_ENLIGHTENMENTS=0` or a host without the feature keeps crosvm's own minimal
leaves (defect 4)), 0011 frame rings take copies of gfxstream scanouts: on Windows a flushed resource went to the
renderer's own presentation and the rings stayed empty; a display that needs frame copies now gets the scanout copy,
0012 frame rings share scanouts as D3D11 textures (`lfr` 1.1, ADR 0017): the ring creates three shared textures and a
shared fence on gfxstream's GPU and has gfxstream copy each scanout into one on the GPU; pixels are read back only
while a pixel consumer is registered (needs the gfxstream patch of `../gfxstream/patches`).
0013 libslirp from a local folder (ADR 0019): with `LUZ_LIBSLIRP_DIR` set to the output of `../libslirp/build.ps1` the
build links its `libslirp.lib` and downloads no prebuilt; crosvm.exe then imports `slirp-0.dll`.
0014 the slirp process relays frames to an external network stack (ADR 0024): with `LUZ_NET_PIPE` naming a named pipe,
the `run-slirp` child connects to it in message mode and moves every message (virtio-net header + Ethernet frame)
unchanged both ways instead of starting libslirp (`net_util/src/slirp/sys/windows/relay.rs`); the runtime sets it when
`luz-net` runs.
0015 memory the guest frees goes back to Windows (ADR 0034): WHPX maps guest memory in 2 MiB blocks on their first touch and
takes them away when the guest reports them free; the balloon is the last device on the PCI bus; the disk and network
processes keep their working set below 128 MiB. `LUZ_GUEST_BLOCKS=0` maps all memory at the start. Its tests:
`cargo test -p hypervisor --features whpx --lib -- --test-threads 1 whpx::guest_blocks whpx::vm::tests` (one thread: the
hypervisor refuses some mappings when several test VMs run at once).
0016 the guest's sound goes to a program of the host (ADR 0036): `LUZ_SOUND` names the pipe that gets what the guest plays,
`<pipe>-in` gives what it records; `off` plays into nothing; without it crosvm uses the Windows devices itself
(`win_audio/src/host_sound.rs`). Its tests: `cargo test -p win_audio --lib host_sound`.
0017 a vsock connection the host closes ends in the guest: the guest gets a reset after the data it was sent and the port is
free for the next program; a connection whose guest has no room waits without keeping the processor busy (defect 14).
0018 a crash leaves a record: with `LUZ_CRASH_DIR` set, an exception nobody handles in any process of crosvm appends one line to
`crosvm-crash.log` there (process, code, module and offset) and writes `crosvm-crash-<pid>.dmp`, a minidump of the stacks without
guest memory; the process ends with the same code as before. `luzvm` names the device's folder. Its test:
`cargo test -p proc_init --test crash_record`. To read a place: `crosvm.pdb` of the same build and `llvm-symbolizer`.
0019 `--input custom[path=<pipe>,config-path=<file>]` works on Windows: an input device described by a file, its events from a
pipe. The gamepad (ADR 0042) is one; axis limits below zero are written as 32-bit two's complement (`4294934528` = -32768).
0020–0023 a running device can be saved and go on in a new process (ADR 0040; crosvm's own `suspend --full`, `snapshot take`,
`run-mp --restore`, over the control pipe of `--socket`):
0020 the 2D display survives the stop of its queue, and a snapshot carries its scanouts and the pictures behind them,
also those in guest memory. Its test: `cargo test -p devices --features devices/gpu,devices/test-util --lib saved_blob`.
0021 a snapshot on WHPX has the processors' complete state (extended registers, the interrupt controller, the synthetic
Hyper-V registers), and the guest's time stands still between saving and going on. Its tests:
`cargo test -p hypervisor --features whpx --lib -- --test-threads 1 whpx::saved_state whpx::guest_blocks`.
0022 the memory of a snapshot: units of 64 KiB that hold only zeros are left out, the rest is packed (LZ4) in pieces of 1 MiB by
several processors. Its tests: `cargo test -p base -p vm_memory --lib` (`zero_pages`, `packed`, `snapshot_restore`).
0023 the writable disk of a running guest may be read by other programs, so that a snapshot can copy it while the guest
stands still; nobody else may write to it. The sound device starts again after such a stop. Its test:
`cargo test -p device_virtio_snd --lib vhost_user::`.
0024 what the guest writes to a serial port on a named pipe leaves in pieces, from a thread of its own, not with a write of the
guest's processor per byte. Its tests: `cargo test -p devices --features devices/test-util --lib serial::`.
0025 a serial port is heard after a restore though input came during it: the port raises its pending interrupt again when it
goes on, because the interrupt controller, restored after it, dropped the first one. Its tests: those of 0024.
0026 several programs of the host at once on one guest port: a port that `LUZ_VSOCK_SHARED_PORTS` names too (ADB's, the agent's
for transfers) serves up to 16 clients, the others of `LUZ_VSOCK_FORWARD_PORTS` one at a time. Its tests: `cargo test -p device_virtio_vsock --lib`.
0027 a read or a write of a named pipe ends before its buffer is freed. A device stopped for a save left its read in progress,
and what came next went into freed memory (the net process ended itself while the machine was saved); now it stays in the
pipe until the device goes on. Its tests: `cargo test -p base --lib named_pipes`,
`cargo test -p device_virtio_net --lib --features slirp`.
0028 a stream of sound goes on after a restore: its state is taken over, and the messages of the guest that the device had in
work are taken again. A machine saved while it played or recorded could not be restored before. Its tests: those of 0023.
0029 a queue that is started again answers where it ended: the place is read from guest memory, not taken from the base of the
ring, which counts the messages in work as answered. After a save during sound the guest heard nothing until its next boot.
Its tests: `cargo test -p devices --features devices/gpu,devices/test-util --lib vhost_user_backend`.
With accelerated graphics (stage A9) the build adds the feature `gfxstream` and `GFXSTREAM_PATH` (`../gfxstream`).
The working copy carries them as local commits (`git log 4cfcb4055c62..`); 0004–0029 are `git format-patch` output, with
the author line set to `The Luzarix Authors <noreply@luzarix.invalid>` (no personal address goes into the tree: replace
it after a `git format-patch`).
Any target folder outside the sources works; the runtime pack takes `crosvm.exe` from it (`build_pack.py`).

## Defects found on Windows (2026-11-29)

| # | Where | What | Spike handling |
|---|---|---|---|
| 1 | `crosvm run` | Disks always become auto vhost-user backends; only the broker (`run-mp`) creates their tubes — `run` panics on `--block` | use `run-mp` |
| 2 | vhost-user net (slirp) | "Starting new queue handler without stopping old handler" when the guest re-initialises the queue; the net process dies and takes the VM down | **patch 0006**: the running queue is stopped before the new one starts (2026-12-01) |
| 3 | virtio-input | A closed event pipe stays readable on Windows; the worker spins on the error (~64 M log lines in 4 min, CPU burnt) | `patches/0001-input-stop-polling-closed-source.patch` |
| 4 | WHPX vCPU | No Hyper-V enlightenments for the guest (`x86/hyperv: HYPERCALL MSR not available`): no reference TSC page, no synthetic timers (the guest clock needs them) | **patch 0010** (2026-12-03): WHPX synthetic processor features; a kernel with `CONFIG_HYPERV` uses hypercalls, the TSC page and `Hyper-V clockevent` (`tests/spikes/a4-hyperv/hyperv_check.py`). The Android GKI kernel has no `CONFIG_HYPERV`: it now accepts Hyper-V as its platform (frequencies from the hypervisor) but uses none of the rest until the own kernel |
| 5 | WHPX vCPU | `msr 0x1A0 write unsupported by WHPX, dropping` (IA32_MISC_ENABLE) | harmless so far |
| 6 | vsock | Guest-to-host connections need `--host-guid`; the host side is `\\.\pipe\<guid>\vsock-<port>` | `--host-guid` + stub listeners |
| 7 | virtio-gpu 2D | `error processing gpu command ResourceFlush: ErrUnspec` repeated | not investigated |
| 8 | vsock | Host-initiated connections are not implemented on Windows (`TODO(b/237811512)`): no ADB to the guest's adbd on vsock 5555 | **patch 0003**: listeners on `\\.\pipe\<guid>\vsock-connect-<port>` for `LUZ_VSOCK_FORWARD_PORTS`, OP_REQUEST / RESPONSE / RST handling - ADB works (2026-11-30) |
| 9 | serial (namedpipe) | crosvm is the pipe server; a client reading and writing one synchronous handle from two threads deadlocks writes behind a blocked read | single-thread `PeekNamedPipe` loop in the bridge |
| 10 | virtio-input | The input worker waits on the pipe handle of its `StreamChannel` source, which does not signal arriving data on Windows: window and external input never reach the guest | **patch 0002 v2**: external source = byte queue + event signalled by the feeder thread (`--input multi-touch[path=\\.\pipe\...]`, `keyboard[path=...]`) - touches reach the guest (2026-11-30) |
| 12 | vsock | Guest → host packets went through a per-connection queue of 256 packets and were **dropped** when it was full (`error sending packet to queue, dropping packet`); a burst of small writes (an agent answer of a few KiB written piece by piece) broke the stream | **patch 0008**: the queue is bounded by the guest's credit in bytes (2026-12-01) |
| 11 | vsock | Host → guest data goes as one packet of header + up to 4096 bytes, which does not fit the rx buffers of a Linux 6.12 guest (smaller than 4 KiB with the header): the packet is dropped (`failed to write 4140 bytes to queue`) and its descriptor leaks; any stream over a few KiB breaks (`adb push`, scrcpy) | **patch 0005**: the data is split into packets sized by each guest descriptor chain (2026-11-30) |
| 13 | virtio-gpu (Windows) | The guest display is capped at 1920×1080 as if it were a window on the host monitor: a 720×1280 phone ran at 720×1080 | **patch 0009**: the soft maximum bounds the long and the short side (4K UHD size for portrait displays) (2026-12-02) |
| 14 | vsock | When the host's program closed its end, the device kept the connection: the guest was not told and the pipe's name stayed taken, so the second transfer to port 9901 found no listener; while the guest had no room for data, the loop spun on the signalled pipe | **patch 0017** (2026-12-23): reset to the guest, the connection leaves the wait until the guest tells of room; 64 MiB arrive unchanged at 17 MiB/s |

Cuttlefish host services the image needs even to finish booting: lights over vsock (system_server waits for
`ILights`), sensors over hvc18 / hvc19 (system_server blocks in `SystemSensorManager`), plus the `frp` partition.
Stand-ins used by the spike: `tests/spikes/a1-crosvm/vsock_stub.py`, `sensors_stub.py`.
