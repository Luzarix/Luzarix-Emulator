# 0023 — The screen stream: the service sends a device's screen to a WHIP server (lea/1 1.6)

- Status: accepted (stage A4, WU-A4-03; ADR 0010 reserved `stream.*`)
- Date: 2026-12-19

## Context

Clients that show a device somewhere else — the Luzarix Workflow Builder's browser UI, a dashboard, a recording —
need its screen as video. Today the engine pulls it with `scrcpy` (an app inside Android: guest CPU, a second encoder,
ADB). Everything needed on the host exists and was measured: the frame ring with texture frames (ADR 0006, 0017),
RGBA → NV12 on the GPU and the hardware encoder reading the texture (WU-A9-03: 0.03 cores for 720p30), the software
path for devices drawn by the processor (WU-A4-03 S1), and the transport spike (S2): WebRTC **WHIP** through `str0m`
(sans-IO, MIT/Apache) to MediaMTX — a browser plays WebRTC natively, the common servers (MediaMTX, Janus, cloud ingest)
take WHIP, the stack is pure Rust; SRT would need libsrt or ffmpeg on the receiving side and no browser plays it.

LVMP reserved `display.stream.start` / `stop` for the runtime and lea/1 reserved `stream.start` / `stop`.

## Decision

- **The service streams** (`luzd`, crate `luz-stream`), not the runtime: encoders are a host resource shared by all
  devices, the service knows its clients and outlives runtimes, and the frame ring is local shared memory the service
  maps like any other consumer. LVMP `display.stream.*` stays unimplemented.
- **lea/1 1.6:**
  - `stream.start {device, url, token?, fps?, bitrate_kbps?}` → `StreamInfo` — `url` is the WHIP endpoint (http or
    https), `token` its bearer token (WHIP's `Authorization: Bearer`), `fps` 1–60 (30), `bitrate_kbps` 200–20000
    (4000). The device must be running (`vm_state` otherwise).
  - `stream.stop {stream}` → `{}`; `stream.list` → `{streams}` (every stream of the service).
  - Event `stream.state` — `StreamInfo` whenever the state changes: `connecting` → `live` → `ended`, with `reason` on
    `ended` (`stopped`, `client_gone`, `device_stopped`, `server`, `error`) and `error` text.
  - `StreamInfo`: `id`, `device`, `url`, `state`, `fps`, `bitrate_kbps`, `source` (`textures` | `pixels`), `encoder`,
    `hardware`, `frames`, `started_at_ms`, `reason?`, `error?`. The token is never returned or logged.
- **A stream belongs to the connection that started it** and ends when that connection calls `stream.stop`, closes, or
  the device stops (its ring closes). No restart, no stream without a client: a forgotten stream would hold an encoder
  session (consumer NVIDIA cards allow a few at once) and upload bandwidth.
- **Pipeline per stream** (one thread): the ring as a texture consumer when the VM shares textures — fence wait, NV12
  on the ring's adapter, hardware encoder on the same device, nothing through the CPU — else as a pixel consumer, NV12
  on the CPU and the hardware encoder when there is one, the software encoder otherwise. H.264 Main (the encoders'
  setting; sent on the answer's H.264 payload type with a Main `profile-level-id` when there is one), CBR, a key
  frame every 2 s and on the receiver's request; frames are taken at most at `fps`, newest first; a still screen sends
  nothing (WebRTC keeps the session with RTCP) and a key frame request then re-encodes the newest frame. ICE: one UDP
  socket, its host candidate on the interface that routes to the WHIP server.
- Being a ring consumer, a stream makes its device "watched" (ADR 0022): it renders at the full rate while streamed.

## Consequences

- The engine and any WebRTC page get a device's screen with ~1 frame of encoder latency and no work inside Android;
  `scrcpy` stays for external emulators and real phones.
- A WHIP server is needed even on one PC (MediaMTX, a single binary, is the documented choice; the engine embeds its
  own endpoint later). Audio, input over WebRTC data channels, several displays and SRT are not part of 1.6.
- `str0m`'s DTLS needs a C build of aws-lc on macOS; phase C picks its `apple-crypto` backend.

## Update 2026-12-19: latency (lea/1 1.7)

- `StreamInfo.latency {p50_us, p95_us, frames}` (optional; in `stream.list` and `stream.state`): per frame sent, the
  host's monotonic clock at the hand-over to WebRTC minus the frame's `time_us` (the same clock, written by the
  producer at publication), over the last 64 frames; a frame sent again for a key frame request is not counted. It is
  the part of the glass-to-glass delay the service adds; `luzctl streams list` shows it (`LATENCY`).
- Clients that need the pictures themselves, not a player, run a WHIP endpoint of their own on loopback: Luzarix's
  automation engine does (a small relay that hands each access unit to its screen streamer), so its devices on this
  emulator need no `scrcpy`. The emulator's manager starts and stops streams from a device window (side bar,
  "Stream the screen").
