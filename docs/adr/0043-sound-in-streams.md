# 0043 — Sound in the screen streams

Status: accepted (2026-12-23), written and checked without Android (2026-12-24). lea/1 1.9 (`stream.start`), LVMP 1.12 (`audio.listen`).

## Context

A stream (ADR 0023) carries the picture only. Since ADR 0036 the device's sound goes through its runtime (`luzvm`), while the
streams run in the service (`luzd`). WebRTC wants Opus.

## Decision

- **`stream.start` takes `sound: true`.** Absent or `false`, the offer has no sound track: programs that read our offer today,
  such as the automation engine's own endpoint, expect the picture alone. `StreamInfo` tells `sound` as it is, and `sound_error` why a stream that was asked for it has none: a server that refuses the
  track gets the picture alone. A device without
  sound (`devices.sound` off, an older pack) refuses `true` with `not_supported` and says which of the two it is.
- **The runtime gives the sound to listeners**, like the frame ring gives the picture:
  - `audio.listen` → `{endpoint, rate: 48000, channels: 2, block_frames: 480}`. The endpoint is a pipe of this computer that only the user can
    open. Several listeners at once are served; the pipe stays for the life of the device.
  - One block each 10 ms while something plays: `u64` time in microseconds (the clock of the frame ring), `u32` bytes, then `i16`
    samples, little-endian. While nothing plays, nothing is sent.
  - **Before the volume of this computer.** Who mutes the device on the desk still hears it in the stream: the volume and mute of
    ADR 0036 are controls of this computer.
  - The times of the blocks follow each other exactly, whenever the periods arrive: a late period belongs where the last one
    ended. What runs over 30 ms ahead of the clock (a burst after a stop) is left out, what stays behind it for half a second
    is put right with silence, and after 200 ms without sound the time starts anew.
  - A listener that does not read loses blocks and is never waited for. Android's sound and the output of this computer do not notice it.
  - Over the network the method is refused, as the other names of this computer are; the stream is the way there.
- **Opus in the service**, 20 ms packets, 96 kbit/s, in the stream's own thread or beside it, never on the runtime's sound path.
- **Picture and sound share one clock.** Both tracks get the time of their source, so the receiver can line them up. The
  sound is never delayed for the picture here; that is the receiver's work.
- **Silence is hardly sent.** After 200 ms without a block the track stops, and its next packet carries the time that passed. While it
  stands, from the first moment of the stream on, one silent packet of a few bytes goes out every 0.4 s: a server starts a stream with
  the tracks that have sent something (MediaMTX waits 2 s), and a device that was quiet then had no sound in its stream for good
  (seen on 2026-12-24).
- A listener counts as somebody who hears the device (ADR 0030, 0036): it keeps its share of the processor.

## Consequences

- One library more: **`opus-pure`** (BSD-3-Clause, pinned to 0.2.6), a port of libopus 1.6 to Rust with its encoder and
  decoder checked against the C library by its authors.
  - No C compiler, no CMake, no build script and no dependency of its own, so the check for macOS on Windows builds it too.
    The bindings to libopus (`opusic-sys`, `audiopus_sys`) need CMake, which building the programs does not; `unsafe-libopus` (libopus
    1.3 translated by a program) has not changed since 2024 and is `unsafe` throughout.
  - It is young (August 2026). It gets samples only, from a pipe of fixed blocks, and nothing it does reaches the picture or the
    device: an error in it ends the sound of one stream. Its decoder reads the packets back in our tests.
  - The parts it was derived from carry the patent grants of Opus (royalty-free, named in its licence text).
- Clients that want the sound themselves can listen without WebRTC.
- The microphone the other way, from a viewer into the device, is not part of this.
