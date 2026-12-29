# luzarix-camera

`libluzcamio.so` gives the image's camera HAL the pictures of the computer the device runs on
([ADR 0038](../../../docs/adr/0038-cameras.md)).

The HAL of the image is Google's emulated one. Its library `libgooglecamerahwl_impl.so` can play a video file as a camera
and does so through `libmediandk.so`. The image pipeline (`rom/pipeline/luzrom/camera.py`) links a copy of that library to
`libluzcamio.so` instead, whose name has the same length:

| File | What it is |
|---|---|
| `src/media.cpp` | the 34 functions of `libmediandk.so` the HAL uses: a "video" without an end, whose frames are the pictures of `feed` |
| `src/feed.*` | the newest picture of each camera |
| `src/link.*` | the connection to the host, `luzarix-camera/1` on vsock port 9903; the other end is `vmm/crates/media/luz-camera` |
| `src/test_picture.cpp` | the moving picture of a camera nobody feeds |
| `src/exports.map` | the exported functions, with the version `LIBMEDIANDK` they have in Android |
| `luzarix-camera.rc` | init's mounts of the changed files over the folders of the HAL's APEX |
| `tests/camera_test.cpp` | the functions as the HAL calls them, with a host played by the test |

## Build

In Linux or WSL, with the Android NDK r30 and nothing else:

```
bash rom/packages/luzarix-camera/build_camera.sh --ndk <android-ndk-r30> --out <folder>
```

It runs the tests, then writes `libluzcamio.so` and `camera.json` (its SHA-256). `build_image.py --camera <folder>` puts them
into an image, which then has the feature `camera_source`.
