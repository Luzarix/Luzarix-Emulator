# Screen stream (lea/1 1.6, latency 1.7, sound and codecs 1.9)

A client asks `luzd` to send a running device's screen, with its sound when asked for, to a **WHIP** server ([RFC 9725](https://www.rfc-editor.org/rfc/rfc9725));
any WebRTC player then shows it (a browser through the server's WHEP or its own page). Decision and reasons:
[ADR 0023](adr/0023-screen-stream-whip.md), sound: [ADR 0043](adr/0043-sound-in-streams.md), codecs:
[ADR 0048](adr/0048-hevc-and-av1-in-streams.md).

## Calls

```json
{"method": "stream.start", "params": {"device": "Phone 1", "url": "http://127.0.0.1:8889/phone1/whip",
  "token": "…", "fps": 30, "bitrate_kbps": 4000, "codec": "h264", "sound": true}}
```

- `url`: the WHIP endpoint, `http` or `https` (the system's TLS and root certificates); `token`: sent as
  `Authorization: Bearer`, never returned or logged; `fps` 1–60 (30); `bitrate_kbps` 200–20000 (4000).
- With a network token below `manage` the host of `url` is the client's own address or one of `network.stream_hosts`, the
  stream talks to that address alone, and `url` in answers and events ends after host and port ([`api.md`](api.md), "What a
  token allows").
- `sound` (1.9): what the device plays, as a second track; left out or `false`, the offer has the picture alone. A device
  without sound refuses `true` with `not_supported` and says why: `devices.sound` is off, its runtime pack does not hand
  the sound over, or it was started with an older runtime.
- `codec` (1.9): `h264` (default), `auto`, `hevc` or `av1`; see [below](#the-codec).
- The result is the stream's `StreamInfo` in state `connecting`; `stream.state` events follow (`live`, then `ended` with
  a `reason`: `stopped`, `client_gone`, `device_stopped`, `server`, `error`, and `error` text).
- `stream.stop {stream}` ends it; `stream.list` shows every stream with `frames` sent so far and, since 1.7, its
  `latency`: `p50_us` / `p95_us` over the last `frames` (at most 64) frames, from a frame's publication in the frame
  ring (`time_us`, this host's monotonic clock) to the moment its encoded picture is handed to WebRTC — the wait for
  the next frame slot at `fps`, the colour conversion and the encoder. The network and the player's buffer come on
  top (on one PC: under a millisecond for the network). A stream ends with the
  connection that started it and with its device.
- A device's screen has at most 8 readers at once: its streams and the windows that show it. A stream beyond that ends at
  once with reason `error`, and `error` says so.

From the command line: `luzctl streams start <device> <url> [--token …] [--fps N] [--bitrate-kbps N]
[--codec h264|auto|hevc|av1] [--sound]` stays connected while the stream lives (Ctrl-C ends it), `luzctl streams list`,
`luzctl streams stop <stream>` ([`luzctl/README.md`](../luzctl/README.md)).

### The codec

- Without a word it is H.264, which every player shows.
- `auto` offers AV1 and HEVC, where this computer encodes them in hardware, then H.264, and the server's answer decides:
  the first codec of the answer is sent. A server that takes only H.264 gets H.264, without a second offer.
- A named codec is the only one offered. A server that does not take it ends the stream with `server`. HEVC and AV1 are
  encoded in hardware only: without an encoder `stream.start` answers `not_supported` with the detail `codec` and the reason.
- `StreamInfo.codec` says what is sent, once the server has answered; `encoder` and `hardware` by what.
- `host.check` lists what there is: `encoders: [{codec, name, hardware}]`, for the graphics card `auto` draws devices with, else
  for devices drawn by the processor. Each encoder was tried with a picture, in a process of its own; the result is kept
  until `refresh`, a refusal for five minutes.

The server passes on what it gets, and records it so: **a player that cannot read HEVC or AV1 shows and plays nothing**. Ask
for them, or for `auto`, when you know the viewers. At the same `bitrate_kbps` HEVC and AV1 give a
better picture, small text above all; for the same picture they need fewer bits, which `bitrate_kbps` then says.

### A stream whose sound is refused

`StreamInfo.sound` tells whether the stream carries sound, from its start on. A server that refuses the sound track, or
answers an offer with two tracks with an error, gets the picture alone, with the same codecs: `sound` becomes `false`
and `sound_error` says why, in a `stream.state` event of its own. The same happens when the device's sound ends while the
picture goes on.

## What is sent

- One send-only video track: H.264 Main, HEVC Main or AV1 Main (8 bit, 4:2:0, no B frames), CBR at `bitrate_kbps`,
  a key frame every 2 s and whenever the receiver asks (PLI / FIR). At most `fps` frames per second, always the newest
  one; a still screen sends nothing, a key frame request then repeats the newest frame.
- GPU devices: the frame ring's shared textures, NV12 on the GPU, the hardware encoder on the same adapter (no pixel
  through the CPU). Devices drawn by the processor: the ring's pixels, NV12 on the CPU, the hardware encoder when there
  is one, else, for H.264, Media Foundation's software encoder. `StreamInfo.source`, `encoder`, `hardware` say which.
- With `sound`, a send-only Opus track: 48 kHz stereo in packets of 20 ms, about 96 kbit/s on top of `bitrate_kbps`. It is
  what Android plays **before** the volume and the mute of this computer: a device that is muted on the desk is heard in
  the stream. While nothing plays, one silent packet of a few bytes goes out every 0.4 s, so that the server knows the
  track: 200 ms after the last sound the track stops, and its next sound carries the time that passed and the RTP marker.
- Both tracks carry the times of their sources on one clock (the frame ring's `time_us`), and are in one media stream
  (`msid`), so a player keeps them in step. Neither waits for the other here: a still screen sends sound only.
- ICE: one UDP socket on the interface that routes to the WHIP server, its host candidate in the offer; the server's
  candidates come with its answer. No TURN.
- A streamed device counts as watched ([ADR 0022](adr/0022-render-rate-by-viewers.md)): it renders at its full rate.

### Who plays what

Tried on 2026-12-24 with MediaMTX, one device with sound:

| Player | H.264 | HEVC | Sound |
|---|---|---|---|
| MediaMTX's page (WHEP) in Chromium 156, headless, Windows with an NVIDIA card | plays | plays | both tracks |
| ffprobe over RTSP | reads | reads | Opus |
| ffplay over RTSP | not tried with a picture | not tried with a picture | plays |

Chrome, Edge, Firefox, VLC and OBS with a window have not been tried, AV1 by none (no encoder). A player that joins over
RTSP while the screen stands completely still gets no picture until the screen changes: it cannot ask for a key frame.

## A local server for tests

MediaMTX (one binary, MIT) with WebRTC on loopback: `webrtcAddress: 127.0.0.1:8889`, `webrtcLocalUDPAddress:
127.0.0.1:8189`, `webrtcIPsFromInterfaces: no`, `webrtcAdditionalHosts: [127.0.0.1]`, any path (`paths: all_others:`).
The WHIP url is `http://127.0.0.1:8889/<path>/whip`, the player `http://127.0.0.1:8889/<path>`. Check end to end:
`tests/spikes/a4-stream/stream_check.py` (recording, latency); a browser playing it: `tests/spikes/a4-stream/player_check.py`
(headless Chrome on the MediaMTX page). Picture and sound without a device or a server: the tests of `luz-stream`
(`vmm/crates/media/luz-stream/tests/sound.rs`); with `LUZ_MEDIAMTX=<mediamtx.exe>` and `--run-ignored all` also through
MediaMTX to a player. Every codec this computer encodes: `tests/codecs.rs`, the same way.
