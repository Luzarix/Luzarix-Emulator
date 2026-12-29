# 0008 — Framework resource overlays per device: no lock screen, screen kept on

- Status: accepted (owner request 2026-12-02: at the lowest level possible, the picture never goes dark, not
  even for a moment, and a device starts already unlocked)
- Date: 2026-12-02
- Extends: 0007 (the screen kept on by the runtime)

## Context

ADR 0007 kept the screen on from the host: settings through the agent and a wake-up when Android slept. Android
still showed a lock screen after every boot, the power key still turned the screen off, and a sleeping display
faded to black first, so the window went dark for a moment. Android has framework settings for each of these
(`config_disableLockscreenByDefault`, `config_shortPressOnPowerBehavior`, `config_displayColorFadeDisabled`), but
they are resources of the framework, not settings.

## Decision

- **Static resource overlays of `android` in the image** (`rom/packages/luzarix-overlays`, built with aapt2 and
  signed with the Luzarix platform key; pipeline `--overlays`, `/product/overlay`):
  - `LuzarixNoLockScreen` — `config_disableLockscreenByDefault` = true: no keyguard from the very first frame,
    while the device has no secure lock (a PIN set by the user still locks).
  - `LuzarixScreenKeptOn` — `config_shortPressOnPowerBehavior` = 0 (the power key does nothing),
    `config_displayColorFadeDisabled` = true (a display turned off anyway stops on its last frame, no fade).
- **Per device**, through Android's own `requiredSystemPropertyName`: each overlay is enabled only when its boot
  property matches — `ro.boot.luzarix.lockscreen=none` (device spec `lock_screen: false`) and
  `ro.boot.luzarix.screen=kept_on` (`keep_screen_on`); `luzrt` writes them into the device's bootconfig. One image
  serves both kinds of devices; the engine's devices keep Android's defaults.
- Since `luz29` a third overlay applies to every device: `LuzarixBluetoothOff` turns Bluetooth off on a new one
  (`def_bluetooth_on`), see ADR 0014.
- Since `luz32` a fourth one applies to every device: `LuzarixTimeFromHost` puts the computer's time before the network's
  (`config_autoTimeSourcesPriority`), see ADR 0040, "Time".
- The runtime layers of ADR 0007 stay (settings, power and sleep keys refused on the board); the wake-up becomes
  a safety net asked every 2 s (a `SLEEP` key event sent over ADB, a device admin).

## Consequences

- Images from `luz17` on carry the overlays; devices made from older images keep their lock screen (their OS disk
  belongs to their image).
- Tools pinned for the image build: aapt2 9.5.3-16666295 and apksig 9.5.3 (Google Maven, SHA-1 checked).

## Evidence

Owner PC, image `luz17` (2026-12-02): `cmd overlay list android` shows both overlays enabled on a manager device;
its first boot opens on the home screen; `input keyevent POWER` leaves it awake; `input keyevent SLEEP` stops the
frames for ~1 s with no frame darker than the content (`sleep_frames` probe), then the runtime wakes it.
