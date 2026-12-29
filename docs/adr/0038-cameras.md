# 0038 — The device's cameras show what the user chooses

Status: accepted (2026-12-23). LVMP 1.12, image feature `camera_source`. Checked in Android's camera app 2026-12-23
(image `luz29`): test picture and still picture upright in both cameras, colours as in the file, released 1 s after the app is
left. A webcam and a video file have only been checked without Android. It needs an image made after this change.

## Context

The image has a back and a front camera already: Google's emulated camera HAL, which draws a scene of its own. An app that
reads a QR code, takes a photo of a document or makes a video call needs a picture the user chooses. A camera HAL of our own
would have to pass Android's camera tests again; the emulated one does, and it can play a video file as a camera.

## Decision

- **The HAL stays, its pictures come from this computer.** Its library plays a video through 34 functions of
  `libmediandk.so`. The image gets a copy of the library that is linked to `libluzcamio.so`
  (`rom/packages/luzarix-camera`) instead: the same functions, but the pictures arrive over vsock. Only the name of the
  library changes, by seven bytes of the same length; the pipeline refuses a library that needs anything else.
- **Laid over, not replaced.** The HAL lives in a signed vendor APEX. The changed files are on the vendor partition, and
  init mounts them over the APEX's folders before the HAL starts. When that fails, the HAL works as before.
- **What the source cannot give is not promised.** The two cameras' descriptions lose raw sensor pictures, ten-bit video and
  depth, and with them the hardware level `3`: the cameras are of the level `FULL`. Apps would get empty pictures instead.
- **The device asks, the computer answers** (`luzarix-camera/1`, vsock port 9903): one picture after a camera is opened and one
  after each the HAL took. A slow device gets fewer pictures, never old ones. Pictures are NV12, uncompressed, with no side
  longer than 1280, and use every number from 0 to 255 as a camera's do (the HAL calls them JFIF).
- **One source for both cameras**, chosen with `camera.source.set`: the test picture (moving, drawn by the device), a webcam, a
  still picture or a video without its sound.
  - Every start of a device begins with the test picture. The choice of a webcam is never kept.
  - The webcam is on only while it is chosen **and** an app uses a camera; it goes off 2 s after the last camera closed.
    `camera.status` and `camera.changed` say both, for a client to show.
  - `camera.source.set` and `camera.webcams` are refused to clients over the network (ADR 0031): they would turn on the
    webcam of the service's computer, or open its files. They hear the name of the source, never a path.
- **Upright in every app.** The sensors lie on their sides in the phone, 90 and 270 degrees, and an app turns their
  pictures back by that and by how the device is held. The runtime turns every picture the other way first, also after
  Android turned the screen (ADR 0035).
- **A still picture is shown whole**, with black borders; a webcam and a video fill the sensor's 4:3 and lose their edges. A
  QR code must not be cut off, and a video call with borders looks wrong.
- **An app that uses a camera is somebody using the device**: it keeps its share of the host's processor (ADR 0030).
- **Media Foundation and Windows' picture decoders read the webcam and the files.** They are part of Windows and use the
  graphics card. Windows N has no Media Foundation; the method says what to install.

## Consequences

- An image without the feature keeps Google's drawn scene, and `camera.*` fails with `not_supported`.
- The camera HAL of another Android build may need other functions: the image build stops then, and `libluzcamio.so` gets
  them.
- A photo is made from the same picture of at most 1280 pixels, enlarged by the HAL. Larger ones would cost every preview.
- The flash, focus and exposure are the HAL's imitation; they do not change the picture.
- macOS needs its own reader (AVFoundation) in `luz-platform`.
