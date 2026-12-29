# gfxstream host backend (Windows)

Accelerated graphics (stage A9, ADR 0017, 0018, 0020): the guest's ANGLE runs on the gfxstream Vulkan driver (`ranchu`,
already in the Cuttlefish images), virtio-gpu carries the Vulkan stream to `gfxstream_backend.dll` inside crosvm,
which renders on the host's Vulkan driver (`graphics: gpu`) or on SwiftShader (`graphics: host-cpu`).

- Source: `https://github.com/google/gfxstream` (= AOSP `hardware/google/gfxstream`), Apache-2.0 / MIT.
- Pinned commit: `d13e5bf96b75fd98e2c42a4c269cc86cde543bfb` (2026-12-16; was `95b2b38a` of 2026-12-01). Since this
  commit the host decodes the guest's reply-less resets and polls an empty ring for a bounded time (upstream
  `9d627f75`, `44d82925`).
- Toolchain: CMake + Ninja of Visual Studio Build Tools, clang-cl / lld-link (LLVM), the MSVC libraries and the
  Windows SDK. The dependencies the CMake build needs are inside the gfxstream tree; Vulkan and EGL are loaded at
  run time (`vulkan-1.dll` of the GPU driver).

## Patches

`patches/0001-luz-shared-frames.patch` (applied by `build.ps1`): `stream_renderer_luz_adapter_luid`,
`stream_renderer_luz_copy_to_shared` and `stream_renderer_luz_release_shared` — gfxstream copies a colour buffer
into a shared D3D11 texture on its own Vulkan device and queue and signals a shared D3D11 fence (timeline
semaphore, `VK_KHR_external_semaphore_win32`), for the frame rings of ADR 0017. The device enables timeline
semaphores and Win32 external semaphores when the GPU has them.

`patches/0002-win32-semaphore-handles.patch`: on Windows the handle of an exported semaphore was never closed
(`close()` sat under `#ifndef _WIN32`) and the duplicate passed to `vkImportSemaphoreWin32HandleKHR` leaked (an
import does not take ownership of a Windows handle); both are closed now.

`patches/0003-luz-traffic-stats.patch`: counters of the guest ↔ host command traffic in the named section
`Local\luzarix-gfxstream-<process id>` (layout in `host/luz_stats.h` of the patch): scanout frames, command
batches read, replies written back (each one a synchronous guest → host call), render-thread sleeps (the guest's
next command must notify the host, a VM exit), replies later than 16 ms and the longest reply delay. One relaxed
atomic add per event. Read by `tests/spikes/a9-gfxstream/gfxstream_stats.py` and per window by `gpu_check.py`
(synchronous calls per frame ≤ 2).

`patches/0004-luz-reply-less-objects.patch`: three commands for the guest driver of
`rom/packages/luzarix-gfxstream-vk` (its Mesa patch 0004), advertised by the new capset field
`vulkanCapset::luzarixFeatures` when Vulkan snapshots are off (as the upstream reply-less resets):
`vkAcquireImageANDROIDAsyncLUZARIX` (image acquisition without a reply — the guest has already waited for the
native fence, the host only signals the semaphore and the fence), `vkReserveBufferIdsLUZARIX` (boxed `VkBuffer`
handles with no buffer behind them yet, kept per device and freed with it — the idea of the preallocated descriptor
sets) and `vkCreateBufferAsyncLUZARIX` (`vkCreateBuffer` on such a handle, without a reply). The decoder cases are
written by hand in the shape of the generated ones; opcodes 299990001–299990003. The host decodes a guest process's
commands in its sequence-number order, so a buffer exists before any later command of the process uses it.

`patches/0005-luz-patient-waits.patch`: a frame may take 60 s before the renderer gives up (was 3 and 5 s). Giving up ends
the whole machine (`VK_CHECK` of a `VK_TIMEOUT`, exit code 0xc0000409), and SwiftShader on a full computer can need longer
than 5 s: seen on 2026-12-28 with the third device that started beside two busy ones. A lost graphics device answers at once,
so nothing waits longer there. Proof: the drawing threads stopped for 12 s while apps opened windows; the old library ended the
machine, the new one went on.

`patches/0006-luz-small-staging-buffer.patch`: the buffer that pixels pass through on their way between the guest and an image
of the host starts with 4 MiB and grows to the largest copy asked for, in steps of 4 MiB up to the 128 MiB it always had. Its
memory is resident from the start, and a device uses a few MiB of it. Every copy is waited for with the renderer's lock held,
so the buffer is idle whenever a larger one takes its place.

Measuring video memory: Windows' per-process counter `GPU Process Memory\Dedicated Usage` counts every import of a
shared allocation into another VkDevice of the process and never takes it back — gfxstream imports each colour
buffer into the guest's devices, so the counter of crosvm grows with every app start while the adapter's memory
does not (NVIDIA 610.88: 8 MB exported, 20 imports → +320 MB in the process counter, +0 on the adapter). Measure the
adapter (`GPU Adapter Memory\Dedicated Usage`) against a baseline: `tests/spikes/a9-gfxstream/vram_check.py`.

## Build

```
./build.ps1 -Source <gfxstream checkout> -Out <build folder> -Llvm <folder with clang-cl.exe> [-Jobs 4]
```

Output: `<out>/gfxstream_backend.dll` and the import library `<out>/host/gfxstream_backend.lib`. File names inside the
library are relative (`source-names.cmake`): no folder of the building computer.

## crosvm with gfxstream

`GFXSTREAM_PATH=<out>/host` and the feature `gfxstream` added to the build line of `../crosvm/README.md`; the
runtime folder gets `gfxstream_backend.dll` next to `crosvm.exe`. Mode `host-cpu` also needs SwiftShader's Vulkan
driver in `lib64/vulkan/` next to `crosvm.exe` (`vk_swiftshader.dll`, `vk_swiftshader_icd.json`); the runtime sets
`ANDROID_EMU_VK_ICD=swiftshader` and gfxstream loads it from there — directly, without the Vulkan
loader, when the process is elevated (the loader then ignores `VK_DRIVER_FILES`).

Spike results and the measurements of each mode: stage A9 (WU-A9-01), `tests/spikes/a9-gfxstream/gpu_check.py`.
