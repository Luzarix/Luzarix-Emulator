# Video decoding `luzarix-video/1`

How the videos of Android's apps reach the decoder of this computer ([ADR 0041](adr/0041-video-decoding.md)). The guest's end is the
Codec2 service of [`rom/packages/luzarix-video`](../rom/packages/luzarix-video/README.md), the host's end is `luzvm video-decoder`
(`vmm/crates/media/luz-video`).

The service in the device connects to the host's vsock port **9904**, once for every decoder an app opens. crosvm passes the
connection to the pipe `\\.\pipe\luzarix-<device>\vsock-9904`, which the decoder's process serves. All numbers are little-endian.

## Greeting

The device, 16 bytes:

| Bytes | |
|---|---|
| 0–3 | `LVID` |
| 4–5 | version, 1 |
| 6–7 | format: 1 H.264, 2 HEVC, 3 VP9, 4 AV1; 0 asks which there are |
| 8–11, 12–15 | width and height the app expects; the stream has the last word |

The host, 16 bytes and a text:

| Bytes | |
|---|---|
| 0–3 | `LVID` |
| 4–5 | version it speaks, 1 |
| 6–7 | 0: the decoder is open; else it is refused and the host closes the connection |
| 8–11 | length of the text that follows, UTF-8, at most 512: why it is refused; the formats (`avc,hevc,vp9,av1` or fewer) for format 0, and the host closes the connection |
| 12–15 | 0 |

The service asks for the formats once, when Android starts, and waits up to 5 s; without an answer it offers none. For a decoder
the host answers within 5 s or the device gives up; until then the device tries again when there is nobody at the port, as
the host's process may just be starting. It refuses a format the graphics card does not decode, pictures above 4096 on a
side or 4096 × 2304 in all, and a ninth decoder at the same time.

## Messages

A header of 24 bytes, then `size` bytes:

| Bytes | |
|---|---|
| 0 | kind |
| 1 | flags |
| 2–3 | 0 |
| 4–7 | `size` |
| 8–15 | `id`: the device's number of an access unit, growing by at least 1 with each, never used again on a connection |
| 16–23 | `time`: when the picture is shown, microseconds, signed |

From the device:

| Kind | | `size` bytes |
|---|---|---|
| 1 unit | One access unit (Annex B for H.264 and HEVC), at most 16 MiB. Flag 1: parameter sets without a picture, which are not answered | the unit |
| 2 drain | The stream ends here: everything inside comes out | none |
| 3 flush | A jump: everything inside is forgotten and not answered | none |

From the host. Every unit without flag 1 is answered once, with a picture or without one, in the order pictures are shown:

| Kind | | `size` bytes |
|---|---|---|
| 1 picture | The picture of unit `id` | 16 bytes and the pixels |
| 2 no picture | Unit `id` gives none: it is a hidden picture, or the stream was damaged there | none |
| 3 drained | Everything before the drain `id` has been answered | none |
| 4 failed | The stream cannot be decoded. Nothing follows, and the device closes the connection | the reason, UTF-8, at most 512 |

In front of the pixels:

| Bytes | |
|---|---|
| 0–3, 4–7 | width, height, both even; they may change from picture to picture |
| 8, 9, 10, 11 | range, primaries, transfer and matrix of the colours in Android's numbers (`C2Color`); 0: the stream does not say |
| 12–15 | 0 |

The pixels are NV12 without padding: `width × height` bytes of luma, then half as many with U and V side by side.

## Flow

Neither end counts messages. The host decodes one unit after the other and waits while the device does not take its pictures.

**The host always reads**, on a thread of its own, also while a picture waits to be taken. crosvm hands on the packets of a
connection one after another, and the device's word that it has room again is one of them: behind a unit the host does not read it would
never arrive, and both ends would wait for ever. Android gives a decoder new units only for pictures it got, so little waits
at the host; with more than 64 MB the host closes the connection.

The device reads pictures and sends units on two threads. After a flush it keeps reading: what was on its way still arrives, and
is thrown away by its `id`.

Closing the connection closes the decoder.
