# 0020 — Our own guest Vulkan driver, paired with the host gfxstream pin

- Status: accepted (stage A9, WU-A9-09; owner 2026-12-18: "build it if it gives performance"; decided by measurement)
- Date: 2026-12-18

## Context

Every app's GLES runs through ANGLE on the guest's gfxstream Vulkan driver. The image carries the driver
of its AOSP base (Mesa 26.1.0-devel in the Android 17 Cuttlefish build, vendor APEX `com.google.cf.vulkan`), while the
host part of gfxstream is ours and pinned (`host/gfxstream`). The two halves speak one protocol, and both evolve: the
host answers old guests, but the gains of the newer protocol need both sides.

Measured with the old driver (WU-A9-04 / 08): 8–14 synchronous guest → host calls per frame (target ≤ 2), among them
`vkResetFences` 2–3 and `vkQueueWaitIdle` 1 per frame; four dEQP-VK failures caused by the driver (identity
properties zeroed in one struct only, no driver id, `inlineUniformBlock` hidden because the driver does not announce
batched inline uniform blocks); the YCbCr image format queries of dEQP 34–40 s each.

## Decision

- **The guest Vulkan driver is ours:** Mesa `gfxstream_vk` built from a pinned Mesa commit by
  `rom/packages/luzarix-gfxstream-vk` (NDK r30, API level 37, virtio-gpu transport only, libc++ and libdrm linked in, a
  small Mesa patch and two shims; `driver.json` pins every input by SHA-256). It replaces the image's `vulkan.ranchu.so`.
- **Guest and host move together:** the Mesa pin and the `host/gfxstream` pin are chosen as a pair from the same weeks
  (now Mesa `8be58d95` of 2026-12-18 with gfxstream `d13e5bf9` of 2026-12-16) and updated together.
- **Gate for every update of either pin:** `gpu_check.py` (traffic per frame, CPU, jank) against the previous pair,
  and `deqp_check.py` with `failures_new` 0 in every subset — `vk,vksync,gles2,gles3` (since 2026-12-19 the `vksync`
  subset with the multithreaded fence cases is part of it, see "Update"); a pair that is slower or fails new cases is
  not taken.
- **How it reaches a device:** the image pipeline installs the driver in place of the APEX's (next step, WU-A9-09 b);
  until then `gpu_check.py` / `deqp_check.py --guest-vulkan` bind-mount it on a running userdebug device.

## Consequences

- One more image component to maintain (a Mesa update every few weeks, with the host pin); in exchange the guest side
  of the graphics path is ours to fix: the next levers — fence status polled with a round trip (3–6 per frame),
  buffers created per frame (2–3) — are guest-driver work.
- The driver no longer needs libOpenglCodecCommon, libbase, libzstd or libc++ of the APEX; it is 1.6 MB stripped
  (the image's: 4.4 MB). Goldfish (the Android Emulator's transport) is not built: this emulator uses virtio-gpu only.
- The driver reports `VK_DRIVER_ID_MESA_GFXSTREAM`, which CTS 17_r3 does not know yet (one dEQP failure kept as known).
- An NDK build has no guest-side shader cache (`-Dshader-cache=disabled`); the host's driver cache and ANGLE's blob
  cache remain (WU-A9-06 measured them as enough).

## Evidence

2026-12-18, reference PC (i5-9400F, GTX 1660, NVIDIA 610.88), luz23, 2 vCPU / 2 GB, host 30–37 % busy with other programs,
one run per pair (`gpu_check.py --guest-vulkan`, reports `<dev root>/reports/a9-gpu-2026-12-18-<pair>.json`):

| Pair (guest driver · host gfxstream) | Settings: sync calls · sleeps per frame | Launcher: sync calls · sleeps | Cores guest + host (Settings · launcher) | p95 ms (Settings · launcher) |
|---|---|---|---|---|
| image · 95b2b38 + 0003 | 8.15 · 10.7 | 14.1 · 21.5 | 0.58 · 0.62 | 7 · 10 |
| image · d13e5bf + 0003 | 8.47 · 6.44 | 13.7 · 14.1 | 0.51 · 0.60 | 6 · 10 |
| **ours · d13e5bf + 0003** | **7.85** · 9.47 | **11.8** · 16.6 | **0.47 · 0.57** | **5 · 9** |
| ours · 95b2b38 + 0003 (unpaired) | 10.0 · 14.6 | — | — | 6 · — |

- With the pair, `vkResetFences` (2–3 per frame) and `vkQueueWaitIdle` (1 per frame) are gone; the unpaired driver on
  the old host is worse (no reply-less resets there) — hence "move together".
- dEQP on the pair (`a9-deqp-gpu-2026-12-18-newguest-host024.json`): VK 354 / 363 Pass (image driver: 350), 1 Fail
  (`driver_id_match`, CTS older than the id), 0 Timeout; GLES2 76 Pass / 0 Fail; GLES3 1098 Pass / 0 Fail; 0 ANR,
  0 crashes. The VK subset ran in 130 s instead of 770 s (cached image format queries).
- One run per pair on a busy host: the direction is clear, the exact CPU figures are not; a quiet-host repeat is queued.

## Update 2026-12-19: fence feedback (patch 0002) and a thread-exit fix (patch 0003)

- **Patch 0002, fence feedback** (Venus' design, `rom/packages/luzarix-gfxstream-vk/README.md`): the state of every
  non-exportable fence lives in a slot of a small host-visible coherent buffer that the end of each signalling
  submission writes on the GPU; status queries and zero-timeout waits are answered in the guest. Same build with the
  switch off / on (`debug.luzarix.vk.fence_feedback`, ×2, host 56–62 % busy): synchronous calls per frame Settings
  7.42 / 7.70 → 4.81 / 4.89, launcher 11.66 / 11.14 → 6.76 / 6.74; `vkGetFenceStatus` per frame 2.9 → 0 and 4.3–5.6 →
  0.84 (the remaining ones precede sync-fd exports, which must stay ordered on the host).
- **Patch 0003, found by the new `vksync` subset**: the multithreaded `api.object_management` cases hung in 3–4 of
  7–10 runs with this Mesa (switch on or off; the image's older driver 0 of 6). With queue-submit-with-commands the
  host decodes a process's rings in per-process seqno order; this Mesa frees a thread's ring when the thread ends after
  waiting only for the ring to be read, and the host dropped packets still waiting for their turn, so every other
  thread of the process waited forever. One call with a reply before the stream goes: 0 of 10.
- Gate on the pair with 0001–0003 (bind-mounted on luz24, 2026-12-19): dEQP-VK 354 Pass · 8 NotSupported · 1 known
  Fail; `vksync` 1053 Pass · 1 NotSupported (the image driver: the same); GLES2 76 / 0 Fail; GLES3 1098 + 1 QW / 0 Fail;
  0 ANR. Image luz25 carries this driver; luz24 (the driver without 0003) is not to be released.

## Update 2026-12-19 (late): reply-less acquisition and buffer creation (patch pair 0004)

- **Host patch 0004** (`host/gfxstream/patches/0004-luz-reply-less-objects.patch`) and **Mesa patch 0004**
  (`rom/packages/luzarix-gfxstream-vk/patches/0004-gfxstream-reply-less-objects.patch`) move together, behind a new
  capset field `vulkanCapset::luzarixFeatures` (set when Vulkan snapshots are off, as the upstream reply-less resets):
  a driver on a host without it keeps the calls with a reply, and the image's older driver ignores the field.
  - `vkAcquireImageANDROIDAsyncLUZARIX`: the guest still waits for the native fence itself; the host only signals
    the semaphore and the fence, so the call needs no reply (1 per frame before).
  - `vkReserveBufferIdsLUZARIX` + `vkCreateBufferAsyncLUZARIX`: the host reserves boxed `VkBuffer` handles for a
    device (batches of 8 … 128, one call with a reply each; freed with the device) and creates a buffer on one of them
    without a reply. The memory requirements are cached in the guest by the creation parameters — Vulkan makes them
    identical for identical `VkBufferCreateInfo` and `pNext` chains — so the first buffer of each kind still goes
    the old way (`vkCreateBufferWithRequirementsGOOGLE`). External memory, opaque capture addresses and capture
    replay always do. Ordering is the host's per-process seqno, like the reply-less resets.
  - Switch for an A/B on one build: `debug.luzarix.vk.async_objects=0`.
- **Evidence** (2026-12-19, luz25 with the new driver bind-mounted, pack 0.2.6 + the new host DLL, host 50–90 % busy
  with other programs — counts per frame are comparable, CPU and jank are not; reports
  `a9-gpu-2026-12-19-ao-{off,on}-r*.json`, `a9-gpu-2026-12-19-async-smoke.json`): synchronous calls per frame,
  switch off → on: **idle 3.97 / 3.71 → 1.01 / 1.00, Settings 4.98 / 4.73 → 1.77 / 1.75, launcher 7.25 / 7.84 →
  2.67 / 2.72**; `vkCreateBufferWithRequirementsGOOGLE` (1.7–3.4) and `vkAcquireImageANDROID` (1.0–1.2) are gone,
  `vkReserveBufferIdsLUZARIX` 0.01 per frame. What remains in Settings is `rcComposeWithoutPost` (1.0, the GLES
  composition of SurfaceFlinger), in the launcher `vkCreateFence` + `vkGetFenceStatus` before sync-fd exports
  (0.84 + 0.84) and `vkCreateImageView` (0.3). The plan's target (≤ 2 per frame) is met in Settings and at idle.
- **Gate** on the pair (`a9-deqp-gpu-2026-12-19-ao.json`): dEQP-VK 354 Pass · 8 NotSupported · 1 known Fail
  (`driver_id_match`); `vksync` 1053 Pass · 1 NotSupported; GLES2 76 / 0 Fail; GLES3 1098 + 1 QW / 0 Fail;
  `failures_new` 0 everywhere; 0 ANR, 0 crashes. One run of the four had its Settings window behind the keyguard
  after a 30-s framework restart (no frames; not the driver) and was repeated.
