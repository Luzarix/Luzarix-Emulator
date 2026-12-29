# 0007 — lvmp 1.4: boot progress (`vm.boot_progress`); a device's screen kept on

- Status: accepted (owner requests 2026-12-02: a live progress bar of the start in the Emulator Manager; the
  picture never goes dark — no screen timeout or anything else)
- Date: 2026-12-02

## Context

A client knew only "booting" until `vm.boot_completed` (20–45 s): no way to show how far the start is. And
Android turns its screen off after its timeout, on the power key, or by the proximity sensor in a call; the
manager's window then shows a black screen until someone wakes the device.

## Decision

- **lvmp 1.4, event `vm.boot_progress`** `{stage, percent, elapsed_ms, expected_ms}` (`BootProgress`, `BootStage`):
  stages in order `vm`, `kernel`, `init`, `system`, `zygote`, `graphics`, `framework`, `completed`, recognised
  from the guest's serial console (kernel and init messages; `luzrt/boot.py`). The percentage is the reached
  stage's share of the boot, moved on by the time elapsed against the device's previous boot (`boot.json` in
  its folder; 45 s for a first boot, 30 s without a record), never back and never to 100 before `completed`.
  Sent on every stage and twice a second until the boot completes, to subscribed clients only.
- **Screen kept on** — a device property, not a protocol method: `device.json` `keep_screen_on` (the
  Emulator Manager sets it, the engine does not). The runtime sets Android's screen-off timeout to its
  maximum and turns the screen saver off through the agent, and wakes the screen within 1.5 s whenever it is
  off (`luzrt/services/screen.py`, agent `power.state`). The phone stays in the hand during calls (no ear
  pose, so the proximity sensor never turns the screen off). The manager has no power-key button.

## Consequences

- `luzrt` negotiates 1.4…1.0; the engine stays on 1.2 and sees no change.
- Battery drain on such devices is the "screen on" drain (`usage: auto` follows the screen).
- `luzvm` (A4) recognises the same stages from its own console and reports them the same way.

## Evidence

`tests/runtime/test_boot_progress.py` (stages, monotonic percent, `boot.json`, payloads against the schema,
settings of the screen keeper); live start in the Emulator Manager on image `luz16`.
