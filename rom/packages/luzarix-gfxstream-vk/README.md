# Guest gfxstream Vulkan driver (`vulkan.ranchu.so`)

The Vulkan driver inside Android that sends Vulkan to the host's gfxstream (stage A9): Mesa's
`gfxstream_vk`, built here from a pinned Mesa commit instead of the one the AOSP base image carries (Mesa 26.1-devel in
the Android 17 image). A newer guest driver pairs with the host pin of `host/gfxstream` and removes host round trips
(reply-less fence / pool / event resets, cached image format queries, no global locks) and the identity / feature
reporting faults of the old one (dEQP-VK).

## What is built

- Mesa `gfxstream_vk` for Android x86_64 with the **NDK alone**: `-Dplatforms=android -Dandroid-stub=true`, only the
  virtio-gpu transport (an AOSP build also compiles goldfish, the Android Emulator's pipe, which needs AOSP's AEMU
  libraries). libc++ and libdrm are linked in; the driver needs only LLNDK libraries (`liblog`, `libnativewindow`,
  `libsync`, `libhardware`, libc).
- `patches/0001-gfxstream-android-ndk-build.patch` (Mesa): goldfish and the real renderControl only when the AEMU
  libraries are present (otherwise the stub renderControl of Linux builds: virtio-gpu takes its capabilities from the
  capset), and four AHardwareBuffer functions in Mesa's link-only `libnativewindow` stub.
- `patches/0002-gfxstream-fence-feedback.patch` (Mesa): **fence feedback** after Venus' design (`FenceFeedback.{h,cpp}`):
  every non-exportable fence gets a slot of a 4 KiB host-visible coherent buffer per device, and a submission that
  signals the fence ends with a batch whose pre-recorded command buffer writes 1 into the slot after all earlier work
  of the queue. `vkGetFenceStatus` and zero-timeout `vkWaitForFences` are answered from the slot, a reset clears it;
  sparse binding and `vkAcquireImageANDROID` disarm the fence until its next reset (the host answers as before).
  Waits with a timeout still go to the host, and the host's own reset waits for the real fence. Off with the system
  property `debug.luzarix.vk.fence_feedback=0` (read once per process; logged by the `MESA` tag).
- `patches/0003-gfxstream-drain-thread-stream.patch` (Mesa): before an exiting thread's stream is destroyed, one call
  with a reply. With the per-process sequence numbers of queue-submit-with-commands the host decodes a process's rings
  in seqno order; Mesa now frees a thread's ring when the thread ends, and an empty ring is not a decoded one — the host
  dropped the thread's last packets and every other thread of the process waited for that seqno for good (dEQP-VK
  `api.object_management.multithreaded_*` hung in 3–4 of 10 runs, 0 of 10 with the patch; the image's older driver,
  which keeps rings until the process ends, 0 of 6).
- `patches/0004-gfxstream-reply-less-objects.patch` (Mesa; pairs with host patch 0004 of `host/gfxstream`, used
  only when the host's capset field `luzarixFeatures` announces it): `vkAcquireImageANDROID` without a reply, and
  buffers created without a reply (`AsyncBuffers.{h,cpp}`). The host reserves boxed `VkBuffer` handles for the
  device in growing batches (8 … 128, one call with a reply per batch); a buffer of a kind created before is made on
  one of them with no reply, and its memory requirements come from a cache keyed by the creation parameters
  (Vulkan makes them identical for identical `VkBufferCreateInfo` and `pNext` chains); the first buffer of every kind
  goes the old way and fills the cache. Buffers with external memory, opaque capture addresses or capture replay
  always go the old way. The encoders are hand-written in `luzarix_async_encode_impl.cpp.inl`. Off with the system
  property `debug.luzarix.vk.async_objects=0` (read once per process).
- `shim/include`: `android-base/properties.h` over the NDK's system properties, and the declarations of four LLNDK
  `ANativeWindow_*` functions.
- Inputs and their SHA-256: `driver.json` (Mesa tarball, libdrm 2.4.133, NDK r30 with API level 37, minigbm's
  `cros_gralloc_handle.h`, `gralloc_cb_bp.h` of the gfxstream checkout).

## Build (Linux / WSL; no network needed once the inputs are downloaded)

```
python3 -m venv --without-pip <tools>
python3 <pip wheel>/pip install --prefix <tools> meson==1.9.1 ninja mako pyyaml packaging   # or any meson >= 1.4
bash build_driver.sh --mesa <mesa-<commit>.tar.gz> --libdrm <libdrm-2.4.133.tar.xz> --ndk <android-ndk-r30> \
    --minigbm <cros_gralloc_handle.h> --gralloc-cb <gralloc_cb_bp.h> --tools <tools> --work <scratch> --out <folder>
```

Output: `<folder>/vulkan.ranchu.so` (stripped, ~1.6 MB), `vulkan.ranchu.json` (its SHA-256, the Mesa commit, the
meson options) and `NOTICE` (the licences of everything linked in, taken from the inputs; minigbm's licence file
is kept in `notices/`). About a minute on 6 cores.

## In the image

`rom/pipeline/build_image.py --guest-vulkan <folder>` (own key only: the main vbmeta covers the vendor partition)
rebuilds the vendor partition with the driver at `/vendor/lib64/hw/vulkan.ranchu.so` (label `same_process_hal_file`
from the vendor's `file_contexts`), the notices at `/vendor/etc/luzarix-gfxstream-vk/NOTICE` and
`/vendor/etc/init/luzarix-vulkan.rc`. The image's own drivers stay in the bootstrap vendor APEX `com.google.cf.vulkan`,
whose `on init` sets `ro.vulkan.apex` so that the Vulkan loader takes the driver from the APEX; in the GPU mode
(`androidboot.hardware.vulkan=ranchu`) the rule sets that property empty at `early-init`, and the loader loads the
built-in driver of /vendor. The CPU modes keep SwiftShader (`vulkan.pastel.so`) from the APEX. `IMAGE.json` records the
driver (`guest_vulkan`: SHA-256, Mesa commit) and the feature `guest_vulkan`.

## Trying another build on a running device

A userdebug device can run another driver until it stops: the file is bind-mounted over the one the loader uses
(`/vendor/lib64/hw/` when `ro.vulkan.apex` is empty, else the APEX's) with the same SELinux label and the framework
restarts. `tests/spikes/a9-gfxstream/gpu_check.py --guest-vulkan <vulkan.ranchu.so>` does this before measuring.

## Licences

Mesa: MIT (the gfxstream guest code MIT / Apache-2.0); libdrm: MIT; minigbm header: BSD-3-Clause; `gralloc_cb_bp.h`:
Apache-2.0; the NDK's static libc++: Apache-2.0 WITH LLVM-exception. The image ships them in `NOTICE` next to the
driver.
