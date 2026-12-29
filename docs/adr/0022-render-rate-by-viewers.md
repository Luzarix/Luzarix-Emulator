# 0022 — The render rate follows who watches the device (LVMP 1.9)

- Status: accepted (stage A9, WU-A9-04 rest: power modes)
- Date: 2026-12-19

## Context

The plan: 60 Hz while a device is shown, 30 / 15 Hz in the background, no frames from a device nobody shows or
streams; the power modes tie the rates to them: `performance` (shown or controlled), `balanced` (a scenario runs in the
background, 30 Hz), `eco` (idle, 15 Hz). `luz-config` has carried `power_mode` since 1.0 (profiles: `minimal` eco,
`automation` and `testing` balanced, `performance` performance) and LVMP has reserved `vm.power_mode.set` since 1.0;
nothing used either.

A still screen already costs nothing (the frame ring publishes only flushed frames, WU-A9-04). What costs is an app
that keeps drawing while nobody looks: a game, a video, an animated page, a scrolling automation — every frame is
guest CPU in the app's render thread and SurfaceFlinger, gfxstream work on the host and GPU time.

The design scouted on 2026-12-19 — crosvm's EDID lists the display at 60 / 30 / 15 Hz, an agent method picks the
mode — does not work with the image: its composer (ranchu hwc3, `display_finder_mode=drm`) makes one display config
per DRM connector from the connector's preferred mode (`findDrmDisplays`, `DrmClient::getDisplayConfigs`) and
re-reads a connector only when it is connected or disconnected. More EDID modes would never reach Android; making them
reach it means our own composer in the vendor partition (AIDL composer3, gralloc, libui) — out of proportion.

Android has the lever already. Since Android 14 SurfaceFlinger can **render below the display mode's rate**, on a
divisor of it and not below 20 Hz (`RefreshRateSelector`, `kMinSupportedFrameRate`); Android 17 has it on by default
(`ro.surface_flinger.enable_frame_rate_override` absent = true → `FrameRateOverride::Enabled`). Our devices report one
60 Hz mode and `supportedRefreshRates [60, 30, 20]`. DisplayManager turns `Settings.System.peak_refresh_rate` into a
render frame rate vote (`PRIORITY_USER_SETTING_PEAK_RENDER_FRAME_RATE`): SurfaceFlinger then wakes and composes at
that rate, and every app's Choreographer gets its frame callbacks at that rate. The agent writes that setting today
(`settings.put`), so no image change is needed.

## Decision

- **Mechanism:** the display keeps its one mode; the runtime caps the render rate with `peak_refresh_rate` through
  the agent (`0` = no cap, Android's own default vote then applies). Rates per power mode on a 60 Hz mode:
  **performance 60, balanced 30, eco 20** (the plan's 15 Hz becomes 20 Hz, the lowest Android renders at on a 60 Hz
  mode). Other mode rates: balanced = mode / 2, eco = mode / 3, each raised to the nearest divisor at or above 20 Hz.
- **Who decides: the device's runtime**, from what it sees itself — no client has to report anything:
  - **watched** — a consumer stays registered in the device's frame ring (seen in two polls 0.5 s apart, so a
    one-shot screenshot is not a viewer): the manager's screen, the stream encoder, OCR, any program that shows or
    encodes the frames → `performance`;
  - **driven** — nobody watches, but a client sent input or read the screen in the last 30 s (LVMP `input.*`,
    `display.screenshot`, `agent.ui.tree`, `agent.input.text`) → `balanced`;
  - otherwise **idle** → `eco`.
  The device's `power_mode` (`luz-config`, the profile's when absent) is the **floor**: the runtime never goes below
  it — `performance` is never capped, `balanced` stops at 30 Hz, `eco` may go to 20 Hz. A higher mode is taken at once
  (within one 0.5 s poll for a viewer, with the call for a driving client); a lower one after 10 s in the lower state,
  so reopening a window does not flap the rate. The cap is set again after every boot (the setting lives in
  `userdata`).
- **A client pins the mode:** LVMP **1.9** implements `vm.power_mode.set` `{mode}` (render rate only; the CPU
  priorities, EcoQoS and the balloon of the power modes stay B5); `{mode: null}` returns to automatic. The pin lasts while the
  runtime runs. `vm.status` gains `power` `{mode, pinned, watched, render_hz, floor}`.
- **Consumers' duty:** a program that stops showing a device's screen (a minimised window, a tile scrolled away)
  closes its ring reader, so the device can drop to its background rate.
- **lea/1 is unchanged:** `power_mode` is part of `luz-config` already, and the pin and the status pass through
  `device.call`.
- Not decided here: the other parts of the power modes (B5), pausing an idle VM, 90 / 120 Hz display modes (`refresh_hz` is not
  passed to crosvm yet), a stream that asks for 30 fps (the stream service is a viewer: `performance` until it asks).

## Consequences

- A device nobody watches draws a third of the frames of a watched one when apps animate; the measured saving is under
  "Evidence". A still screen keeps costing nothing.
- Apps that count frames instead of time (some games) run slower while their device is not watched; such a device
  gets `power_mode: performance` or a pin.
- Clients that keep a ring reader open while hidden keep the device at full rate — correct, but wasteful; the
  manager closes its reader while minimised.
- The lever is Android's: an image whose SurfaceFlinger has frame rate override off renders at the full rate whatever
  the cap — safe, only without the saving. `power.render_hz` is the rate asked of Android; reading the rate Android
  chose needs an agent method (next image).

## Evidence

2026-12-19, reference PC (GTX 1660), image luz25, pack 0.2.5, GPU mode, `tests/spikes/a9-gfxstream/render_rate_check.py`
(caps interleaved ×2, a 45-s window of Settings swipes each; report `a9-render-rate-2026-12-19-r1.json`). The host was
busy (62–98 % in the windows, a build running), so the CPU figures are indicative; the rates are not:

| Cap (`peak_refresh_rate`) | Android's render rate | Frames to the ring / s | Synchronous guest → host calls / s | Host cores (crosvm) | Guest cores |
|---|---|---|---|---|---|
| none | 60 | 7.1 · 10.4 | 136 · 168 | 0.41 · 0.35 | 0.59 · 0.32 |
| 30 | 30 | 4.0 · 4.0 | 72 · 73 | 0.26 · 0.23 | 0.41 · 0.40 |
| 20 | 20 | 3.1 · 3.4 | 45 · 47 | 0.21 · 0.16 | 0.30 · 0.24 |

Frames and calls fall to a half and a third, as the rate; the device's host CPU by about 40 % and 50 %. Idle windows
(home, nothing animating) cost the same at every cap (0.02–0.08 cores).

The runtime's choice on a live device (2026-12-19, pack 0.2.6, luz25, floor `eco`; `render_rate_check.py --policy`,
report `a9-render-policy-2026-12-19-p026.json`), each step by `vm.status` and by the rate Android reports: idle → `eco`
20 Hz; a ring consumer → `performance` 60 Hz after 0.8 s; the consumer gone → `eco` 20 Hz after 11.5 s; one key press →
`balanced` 30 Hz after 0.3 s; pinned `performance` → 60 Hz after 0.6 s; released → `balanced` again.
