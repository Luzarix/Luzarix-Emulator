# 0006 — Own video path: the display's frame ring in shared memory (`lfr/1`, lvmp 1.3)

- Status: accepted (owner request 2026-12-02: a low-level screen transport instead of `scrcpy-server` —
  sharp picture, high frame rate, low latency, no interruptions, no resources spent in the guest)
- Date: 2026-12-02

## Context

The screen reached the engine through `scrcpy-server`: a Java process in the guest that captures the display
through SurfaceFlinger and encodes H.264 on the guest's CPUs (software, no GPU in phase A), then ADB carries the
stream. It costs guest CPU on every frame, adds the encoder's latency and compression artefacts, breaks with
Android releases (3.2 crashed on Android 17) and depends on ADB. The design already puts the capture on the host:
the frame of the 2D scanout is read from the VM, the guest encodes nothing.

## Decision

- **Frame ring `lfr/1`** (`docs/frames.md`): the VM writes every flushed scanout frame straight into a slot of a
  named shared-memory ring on the host (three slots, a seqlock per slot) and wakes each registered consumer
  through its own event. A still screen publishes nothing. Raw RGBA frames: no compression, no artefacts;
  local consumers read them with one copy (or upload them to their GPU directly from the mapping).
- **Writers**: crosvm patch 0009 (a display backend chosen by `LUZ_FRAME_RING`; the WinAPI window stays the
  fallback) until `luzvm` (A4) writes the same layout. The reference reader and writer is the crate
  `luz-frames` (media layer) over the shared sections of `luz-platform`.
- **LVMP 1.3**: `display.frames` (`DisplaySelector` → `FrameRingInfo`: index, protocol, name, width,
  height) names the ring of a display. A new method rather than a member of `display.info`, so 1.2 clients
  that refuse unknown members are unaffected.
- **Consumers**: the Luzarix Emulator Manager draws the ring on its own D3D11 surface (ADR 0007); the engine's
  stream gets a host encoder (Media Foundation, hardware when there is a GPU) reading the ring — `scrcpy`
  stays only for external emulators and real phones. With accelerated graphics (B6) the ring keeps its
  contract; a GPU-texture variant (shared D3D11 / IOSurface handles instead of pixels) would be a new major.
- **Display size** (same patch): crosvm on Windows capped the guest display at 1920×1080 as if it were a
  window on the host monitor, so a 720×1280 phone ran at 720×1080; the soft maximum now bounds the long and the
  short side (4K UHD size for portrait displays).

## Consequences

- One mapping of `3 × width × height × 4` bytes per running display (11 MB at 720×1280, 31 MB at 1080×2400).
- Every consumer is local to the host and to the user who runs the VM; remote viewing goes through the encoder.
- `luzrt` and the engine negotiate 1.3 / 1.2 / 1.1 / 1.0.

## Evidence

`tests/spikes/a4-frames/frame_ring_check.py` on image `luz15` (reference PC, 2026-12-02): swiping between home
screen pages 48.2 frames/s read, none skipped, none torn; publish → reader holding the pixels 0.94 ms median,
2.3 ms max; the frame is pixel-exact (`frame_ring.png`).
