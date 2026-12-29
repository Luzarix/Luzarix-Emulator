# Frame ring `lfr/1`

The own video path of the board (ADR 0006): the VM publishes every frame of a display scanout into a shared-memory
ring on the host. Local consumers (the Luzarix Emulator Manager screen, the host encoder of the engine stream, OCR)
read the frames from there. Nothing runs or encodes in the guest; a still screen costs nothing, because a frame is
published only when the guest flushes the scanout.

Writers: crosvm patch `0009` (interim, `LUZ_FRAME_RING`), `luzvm` (stage A4). Reference reader and writer:
`vmm/crates/media/luz-frames`. LVMP names the ring of a display: `display.frames` (lvmp 1.3).

## Names

| Object | Name (Windows, session namespace) |
|---|---|
| Ring of scanout `n` | `Local\luzarix-frames-<device uuid>-<n>` (file mapping) |
| Event of consumer `k` | `<ring name>-c<k>` (auto-reset event, created by the consumer) |

macOS (phase C): a POSIX shared memory object of the same name without `Local\`, consumers wake on a Mach
semaphore or poll; same layout.

The objects get the default security of the creating process: only the user who runs the VM (and the system)
can open them.

## Layout

All integers little-endian, naturally aligned. "atomic" members are read and written with atomic operations.

Header, offset 0, 4096 bytes:

| Offset | Size | Member | Meaning |
|---|---|---|---|
| 0 | 4 | `magic` | `LFR1` (bytes `4C 46 52 31`) |
| 4 | 2 | `major` | 1 |
| 6 | 2 | `minor` | 1 (0: no texture frames) |
| 8 | 4 | `header_size` | 4096 |
| 12 | 4 | `slot_count` | 2–4 (writers use 3) |
| 16 | 8 | `slot_size` | Bytes of one slot, a multiple of 4096 |
| 24 | 8 | `slot_offset` | Offset of slot 0 (= `header_size`); slot `i` starts at `slot_offset + i × slot_size` |
| 32 | 4 | `writer_pid` | Process of the writer |
| 36 | 4 | `state` | atomic: 1 open, 2 closed (the writer ended or replaced the ring: reopen it by name) |
| 40 | 8 | `published` | atomic: frames published so far (0: none yet) |
| 48 | 4 | `latest` | atomic: slot of the newest complete frame (valid once `published` > 0) |
| 52 | 4 | `features` | atomic, 1.1: bit 0 = the writer publishes texture frames |
| 56 | 8 | — | reserved, 0 |
| 64 | 64 | `consumers` | 8 × u64 atomic: the consumer's process id in the low 32 bits, 0 = free |
| 128 | 256 | `slots` | Slot table: 4 entries of 64 bytes (only `slot_count` used) |
| 384 | 64 | `textures` | 1.1, valid with `features` bit 0: `adapter_luid` (u64), `dxgi_format` (u32, 28 = R8G8B8A8_UNORM), `texture_count` (u32), `width`, `height` (u32), rest reserved |

Slot table entry:

| Offset | Size | Member | Meaning |
|---|---|---|---|
| 0 | 8 | `seq` | atomic: odd while the writer fills the slot, even when it is complete |
| 8 | 8 | `frame` | Frame number: the value of `published` after this frame |
| 16 | 8 | `time_us` | Host monotonic time of the publication, µs (Windows: `QueryPerformanceCounter`) |
| 24 | 4 | `width` | Pixels |
| 28 | 4 | `height` | Pixels |
| 32 | 4 | `stride` | Bytes per row |
| 36 | 4 | `format` | DRM fourcc; `XB24` = bytes R, G, B, X (the `lvb/1` scanout, RGBA8888 with alpha ignored) |
| 40 | 4 | `texture` | 1.1: 1 + the shared texture holding the frame, 0 = none |
| 44 | 4 | — | reserved, 0 |
| 48 | 8 | `fence_value` | 1.1: the frame is complete in its texture once the ring fence reaches this value |
| 56 | 8 | — | reserved, 0 |

The pixels of a slot: `height` rows of `stride` bytes from the slot's start; `stride` = 0 (1.1): the slot carries no
pixels, only a texture.

## Texture frames (1.1, ADR 0017)

With accelerated graphics the frame stays on the GPU. The writer creates `texture_count` D3D11 textures shared with
named NT handles, `<ring>-t<i>`, and one shared `ID3D11Fence`, `<ring>-f`, all on the adapter `adapter_luid`. Per
frame it copies the scanout into the texture after the newest one on the GPU, signals the fence with the frame's
`fence_value` and fills the slot entry (`texture`, `fence_value`) under the seqlock as above. A consumer entry with
bit 32 set is a **texture consumer**; the writer reads pixels back into the slot only while a consumer without
that bit is registered (or when it publishes no textures). A texture consumer opens the textures by name
(`ID3D11Device1::OpenSharedResourceByName`) and the fence, queues `ID3D11DeviceContext4::Wait(fence, fence_value)`
and copies the texture into its own one on the GPU at once (the writer reuses it after two more frames). The
reference reader (`luz-platform` `media::textures`) opens the fence with `D3DKMTOpenSyncObjectNtHandleFromName`
(gdi32) and `ID3D11Device5::OpenSharedFence`: D3D12's `OpenSharedHandleByName` works too, but releasing a D3D12
device takes ~5 s with the NVIDIA driver. `FrameReader::read_pixels` gives the pixels of either kind of frame.

## Writer

1. Creates the mapping (header + `slot_count` slots sized for the scanout), fills the header, `state` = 1.
2. For a frame it picks the slot after `latest` (round robin: never the newest one, which readers take), stores
   `seq + 1` (odd), writes the pixels, fills the entry, stores `seq + 2` (even, release), then `latest` = the slot
   and `published` + 1 (release).
3. Wakes every consumer: for each non-zero `consumers[k]` it sets the event `<ring>-c<k>` (opened once and kept).
   An event that cannot be opened frees the entry.
4. On a size change or at the end it stores `state` = 2 and closes the mapping; a new ring of the same name follows
   on a size change.

## Reader

1. Opens the mapping by name, checks `magic` and `major` (a different major is refused), reads `slot_count`,
   `slot_size`, `slot_offset`.
2. To be woken: creates its event `<ring>-c<k>` for a free entry `k`, then stores its pid (1.1: with bit 32 for a
   texture consumer on the textures' adapter) into `consumers[k]` with a
   compare-exchange from 0 (an entry whose process has ended may be taken over). Without an event a reader polls
   `published` (for example once per vertical blank of its own display).
3. On a wake: `p` = `published` (acquire); unchanged → nothing new. `i` = `latest`; `s1` = `slots[i].seq`
   (acquire); odd → skip; copy or upload the pixels and the entry; `s2` = `slots[i].seq` after an acquire fence;
   `s1 ≠ s2` → the frame was overwritten while read: skip it (the next one comes).
4. At the end stores 0 into its `consumers[k]` and closes the event. `state` = 2 → reopens the ring by name.

With three slots a reader has two frame periods (33 ms at 60 Hz) to copy the newest frame before the writer reuses
its slot.

## Versions

`minor` grows when reserved bytes get a meaning (readers ignore what they do not know); anything else is a new
`major` and a new ADR.
