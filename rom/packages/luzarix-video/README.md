# luzarix-video

The codec service of the board: Android's apps play videos that the computer's graphics card decodes
([ADR 0041](../../../docs/adr/0041-video-decoding.md), protocol [`docs/video.md`](../../../docs/video.md)). The other end is
`luzvm video-decoder` (`vmm/crates/media/luz-video`).

| File | What it is |
|---|---|
| `src/main.cpp` | `android.hardware.media.c2-default-service on\|off`: asks the host for its formats and registers the service |
| `src/store.*` | the list of decoders Android sees, `c2.luzarix.<format>.decoder`, before its own software ones |
| `src/component.*` | one open decoder: its states, its buffers |
| `src/parameters.*` | what Android asks and sets: profiles, sizes, colours |
| `src/session.*` | the work: units to the host, pictures back, flush, end of the stream |
| `src/link.*` | the connection, `luzarix-video/1` on vsock port 9904 |
| `src/picture.*` | copies a picture into Android's buffer |
| `src/formats.*` | the four formats with their profiles and levels |
| `media_codecs_c2.xml` | the limits of the decoders; without an entry here Android does not list one |
| `luzarix-video.rc`, `luzarix-video.vintf.xml` | init's service and its declaration |
| `sources.json`, `sources.py` | the pinned headers and AIDL files of Android's sources |
| `shim/` | stand-ins for headers and AIDL files that these name and nobody uses here |
| `tests/` | a session with Android on one side and the host on the other, both played by the test |

The service is ours; the libraries it runs on are Android's. `rom/pipeline/luzrom/video.py` copies them from the image's module
`com.android.media.swcodec` to `/vendor/lib64/luzarix-video`, because a vendor program may not use a module's. The service is
built against exactly these files, and an image with other ones is refused: build the service again for it.

## Build

In Linux or WSL, with the Android NDK r30; the image pipeline's tools are needed for the first step only:

```
python3 rom/packages/luzarix-video/sources.py fetch <downloads>
python3 rom/pipeline/video_libraries.py <image>/img/super.img <libraries>
bash rom/packages/luzarix-video/build_video.sh --ndk <android-ndk-r30> --sources <downloads> --libraries <libraries> --out <folder>
```

It runs the tests, then writes the service and `video.json`. `build_image.py --video <folder>` puts them into an image, which then has
the feature `video_decoding`.
