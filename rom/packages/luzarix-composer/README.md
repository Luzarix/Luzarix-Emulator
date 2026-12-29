# luzarix-composer

`libluzh.so` lets the frame signal of the image's composer rest while nothing is drawn
([ADR 0054](../../../docs/adr/0054-idle-devices-rest.md)).

Android's drawing program SurfaceFlinger switches the hardware frame signal (vsync) off when it knows the times of the frames
to come. It checks them against the present fences of the composer, and the composer of the image says that its fences are
not reliable. So the signal is never switched off: 60 times a second a thread of the composer and one of SurfaceFlinger wake
up for a picture that stands still. The library ends that without a change of either program:

- the signal's thread waits with `std::this_thread::sleep_for`. The library's own `sleep_for` lasts until SurfaceFlinger calls
  the composer again, once there was no call for a second;
- the library sees the calls because it passes its own function to `AIBinder_Class_define` for the interface
  `IComposerClient`, which goes on to the composer's.

The times of the signal are whole multiples of its period over any pause, so SurfaceFlinger's calculation stays right.

| File | What it is |
|---|---|
| `src/quiet.*` | whether there was a call lately, and the rest |
| `src/composer.cpp` | the two functions the composer finds here before those of the platform |
| `luzarix-composer.rc` | init's mounts of the two files over the folders of the composer's APEX |
| `tests/quiet_test.cpp` | the rest and its end, 500 times |

The image pipeline (`rom/pipeline/luzrom/composer.py`) names the library in the list of the composer service in the place of
`libbase.so`, which has a name of the same length and is brought along by the library.

## Build

In Linux or WSL, with the Android NDK r30 and nothing else:

```
bash rom/packages/luzarix-composer/build_composer.sh --ndk <android-ndk-r30> --out <folder>
```

It runs the tests, then writes `libluzh.so` and `composer.json` (its SHA-256). `build_image.py --composer <folder>` puts them
into an image, which then has the feature `resting_frame_signal`.
