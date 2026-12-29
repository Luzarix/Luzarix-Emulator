# 0021 — A lost GPU restarts the device (lea/1 1.5)

- Status: accepted (stage A9, WU-A9-05 rest: stability)
- Date: 2026-12-18

## Context

A GPU device draws through gfxstream inside its own crosvm process (ADR 0018). When the host GPU is lost — a driver
reset after a hang (Windows TDR, which resets the whole adapter), a driver update or crash, a removed eGPU — every
Vulkan device on the adapter returns `VK_ERROR_DEVICE_LOST`. Since the host pin `d13e5bf9` gfxstream returns that
error to the guest for the guest's own calls, but its own work (colour buffers, composition, the frame copy of
patch 0001) checks every call with `VK_CHECK`: it logs the loss (`logVulkanDeviceLost`, with the driver's fault
report when `VK_EXT_device_fault` is there) and ends the process. So a GPU loss ends the crosvm of every GPU
device at once; the other devices of the service, and the service itself, are not touched — each device is its own
process (isolation holds by construction).

What was missing: the device just stops, with the runtime's last error lines as the reason. Nobody can tell a GPU
loss from a crash, and a user who runs ten devices for an automation finds them all stopped. A GPU reset is
transient by nature: the adapter is back within seconds, and the next start works.

## Decision

- **Runtime**: when crosvm ends while the device ran and nobody asked it to stop, `luzrt` reads the end of
  `crosvm.log` for the loss markers of gfxstream and Windows (`VK_ERROR_DEVICE_LOST`, `device lost`,
  `DXGI_ERROR_DEVICE_REMOVED`, `DXGI_ERROR_DEVICE_RESET`). It then sends `vm.state_changed` `{state: stopped,
  reason: gpu_lost}` (a documented value of the member LVMP always had, so no new LVMP version) and writes `exit.json`
  `{reason, detail, booted, at_ms}` into the device folder — the event can be lost when the pipe closes with the
  process, the file cannot; the service removes a stale one before each start. Other ends keep `reason` absent
  (`crashed` is a later reason, not decided here).
  The runtime also records the loss in the GPU cache of ADR 0018 (per GPU, driver and gfxstream build) as an
  **incident**: losses less than 60 s after the previous one belong to the same incident (one adapter reset ends
  every GPU device at once).
- **Fallback**: `auto` starts on the processor, with a `fallback` notice, while the chosen GPU had **3 incidents in
  the last 30 minutes**; older incidents stop counting, and a driver or runtime pack update starts a new cache entry.
  An explicit `gpu` device never falls back. A loss before the boot is reported and counted the same way (it is not
  the driver failing gfxstream, so it is no ADR 0018 failure), but the start just fails: no restart.
- **Service**: a device that ended with `gpu_lost` **after its boot** is started again by the service, with its own
  settings, after a pause (5 s, then 15 s, then 45 s) so the adapter is back and the devices of one loss do not all
  start in the same second; at most **3 restarts in 30 minutes** per device, one more loss in that window leaves it
  stopped with the error. A stop or start by a client in between cancels a pending restart.
- **lea/1 1.5**: `device.state` (`StateChange`) gains `cause?` — `gpu_lost` — with `stopped`, and `restart?`
  (`{attempt, of, after_ms}`) with the `starting` the service begins on its own (`by` absent); `DeviceInfo.error`
  keeps the human text. Clients show "the graphics card was reset — restarting (1 of 3)".
- Not decided here: restarting after other crashes, a hang without a reset (the frame watchdog of the stream
  service, WU-A4-03), keeping a device's apps across the restart (snapshots, phase B).

## Consequences

- A TDR costs a reboot of each GPU device (20–60 s) instead of a stopped fleet; apps lose their state as on a phone
  that restarted. Three resets in half an hour point at a real fault (a bad driver, an overheating card): an `auto`
  device then lands on the processor, slower but running, with the reason shown; an explicit `gpu` device stops
  after its fourth loss.
- The markers are text of gfxstream's and crosvm's logs: a gfxstream update that rewords them is caught by the
  runtime's unit test on a recorded log, which every host pin update runs (ADR 0020 gate).
- A real TDR is not provoked on the reference PC (it resets the desktop's GPU too); the check kills a GPU device's crosvm
  after writing gfxstream's loss line into its log (`tests/spikes/a9-gfxstream/gpu_loss_check.py`).

## Update 2026-12-23: every end has a reason

- A device that ends without anybody asking says why. The runtime writes `exit.json` with the reason `vm_ended` and a sentence in
  `detail`: which process of crosvm ended with which code, or where it crashed (crosvm patch 0018 leaves the place in
  `crosvm-crash.log` and a minidump beside it), and the last error of its log. `device.state` carries the sentence as `error`.
- A device that never booted always has a reason; one that had booted has none when Android itself switched it off or
  restarted it. The service does not start such a device again: only a lost GPU is known to be worth another try.
