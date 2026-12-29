# 0048 — HEVC and AV1 in the screen streams (lea/1 1.9)

- Status: accepted
- Date: 2026-12-24

## Context

A stream (ADR 0023) is H.264 Main. Every player knows it, but a screen with small text needs about twice the bits of HEVC and
more than twice of AV1 for the same picture, and the graphics cards of the last years encode both in hardware. ADR 0023 left
other codecs open.

## Decision

- **`stream.start` takes `codec`**: `h264` (default), `auto`, `hevc`, `av1`. `StreamInfo.codec` says what runs. The server decides about
  the codec without knowing its viewers: one in a browser without HEVC would see nothing. So a client that says nothing gets what every
  player shows, on every computer the same and as before 1.9; whoever knows the viewers asks for more.
- **`auto` offers what this computer encodes in hardware**, and H.264 always (a device drawn by a graphics card without any encoder has none, as before). The offer lists AV1, HEVC, H.264 in this order, and the
  server's answer decides. A server that only passes H.264 on gets H.264, without a second try. A named codec offers only that one and fails with `server`
  when it is refused: whoever names one wants to know.
- **Hardware only** for HEVC and AV1. In software they cost more processor than the devices themselves; without a hardware encoder a named codec
  is refused at once with the reason, and `auto` leaves it out. H.264 keeps its software way.
- **The encoder** (`luz-platform`, Media Foundation) becomes one type with the codec as a parameter: the asynchronous transform, the textures and the
  life of the object (the release of 2026-12-23 that kept NVIDIA's transform alive) are the same for all three and stay in one place; only the media types,
  the settings and the reading of key frames differ. The choice of a transform is made once per adapter and codec, by starting it with a frame, and kept for the
  life of the service: a listed encoder that does not run is not offered. The trying happens in a child process of the service (`luzd encoder-probe`),
  as the check of gfxstream does: the drivers stay out of the service until a stream runs, and one that crashes or hangs costs an answer. A refusal
  is asked for again after five minutes (all sessions of the encoder may be in use), and `host.check` with `refresh` asks all anew.
- **The encoder of a stream opens after the server's answer**, for the first codec of the answer; when it refuses the size of the screen, the next codec
  of the answer is taken.
- **A picture leaves as soon as it is encoded, with the time of its own frame.** A hardware encoder is done with a frame a little after it took it. The
  stream asks for what is ready while a frame is being encoded: it used to take it with the next frame, so on a screen that stood still the last change
  stayed in the encoder. `StreamInfo.latency` counts until the encoded picture leaves.
- **With sound** (ADR 0043) the second offer, after a server that answers two tracks with an error, has the same codecs without the sound. A server that
  answers and takes none of the codecs gets no second offer: it would say the same.
- **Parameters**: HEVC Main and AV1 Main, 8 bit, 4:2:0, no B frames, constant bitrate at `bitrate_kbps`, a key frame every 2 s and when the receiver asks. The default
  bitrate stays 4000 kbit/s for all: the gain is a better picture. A person who wants fewer bits says so.
- **`host.check`** lists the encoders (`encoders: [{codec, name, hardware}]`), so that a client shows only what there is.

## Consequences

- The recording of a WHIP server holds what was sent: a player that cannot read HEVC cannot play it. The documentation says so beside `codec`.
- Tests: the packets of each codec against the reader of the WebRTC library, the choice for every kind of answer; live with MediaMTX, which passes all three.
- macOS follows with VideoToolbox behind the same type.
