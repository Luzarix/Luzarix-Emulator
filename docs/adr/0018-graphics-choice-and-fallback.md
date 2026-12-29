# 0018 — Graphics choice, host check and fallback (lea/1 1.4, LVMP 1.8)

- Status: accepted (stage A9, WU-A9-07)
- Date: 2026-12-05

## Context

`luz-config` 1.3 `gpu.mode` lets a device ask for `auto | gpu | host-cpu | guest-cpu`, and the runtime resolves
`auto` by looking for a hardware GPU in the Vulkan loader. That is not enough for a public emulator on unknown
PCs:

- a laptop has two GPUs: the one that renders must be the one the screen's presenter runs on, or the frame leaves the
  GPU (ADR 0017: shared textures are opened on the adapter of the frame ring's LUID);
- a Vulkan driver can be listed and still fail gfxstream (too old, a layered driver, a broken install) — the device
  would crash at start, every start;
- nobody outside sees which path a device took, or why it is slow: the user learns it from the frame rate.

The rule of the host readiness check holds here too: a functional test decides, flags only hint.

## Decision

- **Choice of the GPU** (runtime, before the VM): the Vulkan devices of the host with their LUID
  (`VkPhysicalDeviceIDProperties`); the GPU that renders is the hardware Vulkan device whose LUID is the first
  hardware DXGI adapter by `EnumAdapterByGpuPreference(HIGH_PERFORMANCE)` (on a desktop: the one GPU; on a laptop:
  the discrete one); without a match the best by gfxstream's own order (discrete, integrated, then API version).
  gfxstream gets it as `ANDROID_EMU_VK_SELECT_GPU=<index>` (the loader's order, the same in both processes). The
  ring's textures are created on that LUID and the manager's presenter opens its device **on the ring's adapter**,
  so on a hybrid laptop the frame stays on the discrete GPU and DXGI presents it across adapters.
- **Implicit Vulkan layers** (added 2026-12-25): recorders and overlays (OBS Studio, Steam, RivaTuner) register a layer
  that the Vulkan loader loads into every Vulkan program, so their code ran inside crosvm between gfxstream and the
  driver. `luzvm` reads the registered layers at its start and sets the variable by which each of them is switched off
  (its manifest has to name one); the check and crosvm inherit them, so both see the same devices in the same order.
  The layers of the graphics drivers themselves stay: they say which card of a laptop a program gets. The loader's
  filter `VK_LOADER_LAYERS_DISABLE` was tried first: the loader does not read it in a program that runs as
  administrator.
- **Known problem drivers**: a data list in the runtime (`luzrt/data/gpu_drivers.json`: vendor, devices, driver
  versions below a bound, driver id → the issue and the hint "update the driver"); a listed GPU is not used by
  `auto`. Rules without a list: Vulkan below 1.1 (gfxstream needs it), software devices (CPU type) never count.
- **Functional check**: before a GPU start the runtime starts gfxstream itself (`stream_renderer_init` with the
  device's flags, then teardown) in a child process with a 20 s limit; the result is kept per (GPU vendor and device
  id, driver version, gfxstream build) in the service's cache folder, so it runs once per driver or runtime update
  (~1 s). A crash, a timeout or an error code is a failure with gfxstream's last error lines as the reason.
- **Fallback**: `auto` falls back to `guest-cpu` (never to `host-cpu`, which measured worse, WU-A9-01) when the
  chosen GPU is listed, fails the check, or failed a start before: a GPU device whose VM ends before Android booted
  is recorded in the same cache as a failure of that driver. An explicit `gpu` does not fall back: the start fails
  with the reason.
- **LVMP 1.8**: `vm.status` gains `graphics` (`VmGraphics`): `requested` (`auto | gpu | host-cpu | guest-cpu`),
  `mode` (`gpu | host-cpu | guest-cpu`), `reason`, `gpu?` (`GpuInfo`: name, kind, vendor and device id, driver,
  Vulkan version, LUID, texture frames), `fallback?` — set only when `auto` found a GPU and could not use it.
- **lea/1 1.4**:
  - `DeviceInfo.graphics` (`VmGraphics`) for the running instance, kept after a stop until the next start;
  - event `device.graphics` `{device, graphics}` once per start, as soon as the service learns it; clients show
    `fallback` as a notice ("drawing on the processor: …");
  - method `host.check` `{refresh?}` → `HostCheck` `{checked_at_ms, checks, gpu}`: `checks` are rows for people
    (`id`, `status` `ok | warning | blocker | unknown`, `message`, `hint?`) — `hypervisor.present`,
    `hypervisor.functional`, `gpu.vulkan`; `gpu` (`HostGpu`) is the typed part: `tier` (`vulkan` — a GPU renders;
    `compat` — there is a GPU but devices draw on the processor; `software` — no GPU with Vulkan), every Vulkan
    device (`GpuInfo` + `issue?`), `chosen?` and the functional check (`probe?`: `ok`, `ms`, `error?`, `cached`).
    The service keeps the result until `refresh` or its restart; the GPU part comes from the runtime pack
    (`python -m luzrt.graphics check` today), which carries gfxstream.
- `luzctl host check` prints the rows and the GPU part; the manager shows the GPU line in the graphics choice and
  the fallback notice.

## Consequences

- A driver that breaks gfxstream costs one failed check (or one failed start) per driver version, then devices boot
  on the processor with a visible reason; updating the driver retries the GPU by itself (new cache key).
- On a hybrid laptop the discrete GPU renders and the presenter follows it; the integrated GPU is used only when it
  is the only one.
- The check needs the runtime pack: a service without gfxstream reports `software` with the reason.
- Not covered here (WU-A9-05): a device that loses its GPU while running (TDR, `VK_ERROR_DEVICE_LOST`).
