# 0041 — Videos in apps can be decoded by the host

Status: accepted (2026-12-24); off unless switched on since 2026-12-27, see "Measured". LVMP 1.12, `luz-config` 1.4, image feature `video_decoding`.

## Context

Android plays videos with its software decoders: the guest's processor decodes every picture, and with several devices that
play videos the computer has little left for anything else. The computer's graphics card has circuits for the same work, and
Windows offers them to every program (Media Foundation over Direct3D 11).

The published image has no Codec2 service of a vendor and none for V4L2, so the guest side has to come from us whatever
the way to the host is. Two ways were looked at:

- **virtio-media**: the guest's kernel has the driver, crosvm the device, but only for Linux: it is built on file
  descriptors and on a V4L2 library that needs Linux. On Windows it would be a device and a V4L2 decoder of our own in
  crosvm, and a Codec2 service that speaks V4L2 on top.
- **A channel of our own over vsock** to a Codec2 service that knows its host.

## Decision

- **A channel of our own, `luzarix-video/1`** ([`video.md`](../video.md)), vsock port 9904. Every open decoder of an app is one
  connection, made by the guest. No change of crosvm or of the kernel, and the same on macOS later.
- **Android's own libraries, our component** (`rom/packages/luzarix-video`). The software codec module of the image
  (`com.android.media.swcodec`) carries everything a Codec2 service consists of: the interface, buffer pools, parameters.
  The image build copies these libraries to the vendor partition beside a small service of ours, which offers
  `c2.luzarix.avc.decoder`, `.hevc.`, `.vp9.` and `.av1.` and runs in the policy's domain for codecs (`mediacodec`), which
  gets vsock and the memory of the message queues apps make (`memfd_file`), as Android's own codec service has it; nothing else.
- **The decoder is a process of its own** (`luzvm video-decoder`), one for each device, started and watched by the device's
  runtime. The streams come from apps and web pages, and they go through a parser of Windows and a driver: when they end
  that process, the videos stop with an error an app understands, the device goes on, and the next video gets a new
  process. It runs above normal priority, because an app waits
  for the opening while the computer may be busy. It may use at most 2 GiB of memory, 8 decoders at a time, and pictures up to 4096 × 2304. It ends itself 30 s after
  the last video and a small one takes its place, so the graphics driver is not kept in memory for nothing.
- **Only what the graphics card decodes.** That process asks Windows while Android starts, and the service in the device asks
  the process; no start waits for it. A format without a hardware decoder is not offered, and Android's software decoder
  plays it as before; a decoder of Windows on the processor would gain little and take another core. The list is in
  `vm.status` (`video`).
- **When it cannot be opened, Android goes on by itself.** The service connects to the host while the app opens the decoder;
  without an answer in 5 s it says "no resources", and Android takes the next decoder in its list, the software one.
- **Pictures come back as NV12 and are copied** into the buffers Android gave (one copy in the guest). 8 bits only: ten-bit
  streams stay with the software decoders, which is why the formats are offered with their 8-bit profiles.
- **`devices.video_decoding` of `luz-config`** switches it on for a device; it is off in every profile, because today it costs more
  than it saves.

## Measured

2026-12-27, `tests/spikes/release/release_numbers.py`, parts `video` and `video_watched`: 1080p videos of 600 pictures in a device with
2 processors, i5-9400F, GTX 1660, quiet computer, medians of 3 rounds. Processors in use by the whole device, the guest and its processes on the host:

| | Graphics card's decoder | Android's own decoder |
|---|---|---|
| H.264, 30 / 60 pictures a second | 0.91 / 1.61 | 0.46 / 0.87 |
| HEVC, 30 / 60 | 0.83 / 1.53 | 0.41 / 0.72 |
| VP9, 30 / 60 | 0.87 / 1.63 | 0.34 / 0.64 |
| As fast as it goes, H.264 / HEVC / VP9 | 93 / 97 / 89 a second | 151 / 184 / 184 a second |

Both kept the speed asked for, without a late picture. The context above is right about the work of decoding, but moving the finished
pictures through vsock into the device costs more than Android's decoders need for the whole of it.

## Consequences

- An image without the feature, a Windows without the codec (HEVC and AV1 come from the Microsoft Store) or a graphics card
  without a decoder: nothing changes, and `vm.status` says why the list is empty.
- The pictures cross vsock: 1080p at 30 pictures a second is 93 MB/s. The decoder's process alone gives 160 to
  190 pictures of 1080p a second through its pipe (GTX 1660, the processor full with other work); the rest of the way is what makes
  it slow. The next step is the picture staying on the graphics card: the decoder's texture into the colour buffer
  gfxstream keeps for the same Android buffer. It needs crosvm and is not part of this.
- An update of the software codec module inside a device does not touch the copies; a new Android build gets them from its own
  image, and the build stops when a library is missing or new ones are needed.
- Encoding (a video call sends, the screen recorder writes) stays in software.
- Protected videos (DRM with a secure decoder) are not offered: there is no secure path, and we do not claim one.
- macOS needs a decoder in `luz-platform` (VideoToolbox) behind the same protocol.
