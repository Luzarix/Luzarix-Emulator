# 0017 — Texture frames in the frame ring (`lfr` 1.1): the frame stays on the GPU

- Status: accepted (stage A9, WU-A9-02, measured 2026-12-04)
- Date: 2026-12-04

## Context

With accelerated graphics (gfxstream on the host's Vulkan driver, spike WU-A9-01) the guest's frames are rendered
on the host GPU, but the frame ring `lfr/1` (ADR 0006, `docs/frames.md`) carries pixels in shared memory: on every
flush crosvm reads the scanout back into a slot (patch 0011, ~3.7 MB per 720×1280 frame) and the manager uploads it
to its GPU again. Two copies through the CPU per frame, on the path whose targets are 60 frames per second and no
CPU work for pixels (stage A9). gfxstream can export the memory of a scanout colour buffer (an NT handle of
Vulkan memory, also for non-blob resources) and crosvm can import such an image into a Vulkan device of its own.

## Decision

- **`lfr` 1.1** (a minor version: same names, same layout; 1.0 readers and writers keep working):
  - `consumers[k]` bit 32 = **texture consumer**: the reader takes textures and needs no pixels. A consumer with
    the bit clear (every 1.0 reader) still gets pixels.
  - Header offset 52, `features` (u32): bit 0 = the writer publishes texture frames.
  - Header offset 384, the texture block (64 bytes): `adapter_luid` (u64, the DXGI adapter of the textures),
    `dxgi_format` (u32, `DXGI_FORMAT_R8G8B8A8_UNORM` = 28), `texture_count` (u32, = `slot_count`), `width`,
    `height` (u32), the rest reserved.
  - Slot entry offset 40, `texture` (u32): 1 + the texture that holds this frame, 0 = none (the zero bytes of a
    1.0 writer read as "none"); offset 48, `fence_value` (u64): the frame is complete in the texture once the
    ring's fence reaches this value. `stride` = 0 means the slot carries no pixels; a 1.1 reader that needs pixels
    of such a frame (a screenshot) reads its texture back itself.
  - Named objects (Windows, session namespace, default security of the writer): texture `i` = `<ring>-t<i>`
    (a D3D11 texture shared with an NT handle of that name, `IDXGIResource1::CreateSharedHandle`), the fence =
    `<ring>-f` (an `ID3D11Fence` created shared, `CreateSharedHandle` with that name).
- **Writer:** publishes textures only on the adapter it renders on. For a frame it takes the texture after the
  newest one (round robin, never the newest), copies the scanout into it on the GPU, signals the fence with the
  frame number, then fills the slot entry as in 1.0 (seqlock). Pixels are read back only while a pixel consumer is
  registered (screenshots, 1.0 readers); with texture consumers only, `stride` = 0 and no CPU copy is made.
  With gfxstream the copy is made by gfxstream itself, on the Vulkan device and queue that rendered the frame
  (ordering for free, no second device that would have to match the image's create parameters): a small
  gfxstream patch adds an entry point that imports a D3D11 texture (`VK_KHR_external_memory_win32`, D3D11 texture
  handle type) and the fence (`VK_KHR_external_semaphore_win32`, D3D12 fence handle type) once, copies a colour
  buffer into the texture and signals the fence with a value, and one that returns the adapter LUID. crosvm's frame
  ring display creates the textures and the fence on that adapter (D3D11, the `windows` crate) and calls it on each
  flush instead of the readback. `luzvm` later does the same.
- **Reader:** registers with bit 32 only if `features` bit 0 is set and its D3D11 device is on `adapter_luid`;
  otherwise it registers as a pixel consumer. It opens the textures by name
  (`ID3D11Device1::OpenSharedResourceByName`) and the fence (open the named handle, `ID3D11Device5::OpenSharedFence`).
  On a wake it reads the newest entry under the seqlock, queues `ID3D11DeviceContext4::Wait(fence, fence_value)` and
  copies the texture into its own one on the GPU right away (the writer reuses it after two more frames, the same
  rule as for pixels), then presents or encodes from its copy.
- LVMP `display.frames` is unchanged (`protocol: lfr/1`); the minor version is in the ring's header. The 2D
  scanout (`graphics: guest-cpu`) publishes pixels only, as today.

## Consequences

- Main path without CPU copies: gfxstream renders → one GPU copy into the shared texture → the manager's screen
  and the hardware encoder (WU-A9-03) read it on the GPU. Screenshots and other pixel readers still work.
- Textures are tied to one adapter: on a hybrid laptop the manager must use the device's GPU (WU-A9-07 picks the
  same adapter for both).
- The writer needs a Vulkan device of its own in the crosvm process (crosvm already builds `vulkan_display`).
- macOS (phase C): the same block with IOSurface IDs instead of names; decided then.

## Alternatives rejected

- A new major `lfr/2`: breaks the screenshot / OCR readers for no gain; the additions fit the reserved bytes.
- Duplicating handles into each consumer: needs a control channel per consumer; named objects need none.
- DXGI keyed mutexes per texture: lock-step between writer and reader; a fence value per frame lets both run.
