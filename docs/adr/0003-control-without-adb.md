# 0003 — Device control without ADB

- Status: accepted (owner request 2026-11-30)
- Date: 2026-11-30

## Context

The owner wants an alternative to ADB inside the emulator core for realistic taps, text in any keyboard layout,
sensor values and other control, "as trusted as possible". ADB leaves visible traces (`ADB_ENABLED`, developer
options), `input tap` produces events of a virtual input device, mock locations set the mock flag. The scope of ADR 0000 stays:
a coherent device of its class; no impersonation of a real model, no hiding of virtualization, no bypass of Play
Integrity, anti-cheat or anti-fraud.

## Decision

Two control paths, both owned by `luzvm`; ADB only in developer mode and off by default.

| What | Path | Why it is realistic |
|---|---|---|
| Touches, swipes, multi-finger gestures | virtio-input multitouch of the board (`input.touch`) | the guest kernel sees a hardware touchscreen (`INPUT_PROP_DIRECT`); events carry slots, tracking ids, positions and, in our device config, pressure and contact size; host-side gesture models (`luz-signals`) give human timing and paths |
| Keys, text of any layout | virtio-input keyboard (`input.key`, `input.text`) with a layout-aware mapping Unicode → scan codes; the guest's hardware keyboard layout is set by the agent once | typing comes from a hardware keyboard with real key-down / key-up timing |
| Characters no layout has (emoji, rare scripts) | `luzarix-agent` commits text (`input.text` fallback) | only when the keyboard path cannot type it |
| Sensors, GNSS, battery, modem, Wi-Fi | Cuttlefish-compatible host services (hvc / vsock) fed by `luz-signals` (`sensor.*`, `gnss.*`, `modem.*`) | values arrive through the hardware HALs: no mock-location flag, no test providers |
| Props, locale, time zone, clipboard, app operations, allow-listed commands | `luzarix-agent` over vsock (`agent.*`) | a privileged system app signed with our platform key; no adbd |

Agent channel: host-initiated vsock to the agent's port (board channel `luzarix-agent`); the host authenticates with
a per-instance key that only the host and the agent domain can read (A3 / A4: SELinux domain of the agent, key on a
dedicated console port, not in a system property). Guest apps cannot connect to it.

## Status of the spike (2026-11-30)

- crosvm patch 0004: the board's `Luzarix Touchscreen` advertises `ABS_MT_PRESSURE` (0–255) and
  `ABS_MT_TOUCH_MAJOR` / `MINOR` (display pixels); Android's InputReader reports PRESSURE and SIZE axes for it.
  The runtime sends a fingertip contact model (6.5–9.5 mm at the screen density, growing with pressure) and never
  a zero pressure (Android would take it for hovering). `Luzarix Keyboard` adds the phone keys (APP_SWITCH, SEARCH,
  META, media, camera, wake-up) to the default virtio keyboard.
- The engine routes taps, long presses, swipes, keys and US-layout text of built-in `lvb` devices through LVMP
  (the engine's input model: human timing, pressure curve, curved eased swipes);
  ADB `input` stays the fallback when the hardware path refuses.
- Text: the board keyboards are physical keyboards to Android, which then hides the on-screen keyboard; the runtime
  sets `show_ime_with_hard_keyboard` (image overlay default from A3). Text of any layout goes through the agent
  (A3): primarily as IME commits from a Luzarix input method with per-character human timing — the way text
  arrives from a phone's on-screen keyboard — and through the hardware keyboard with a matching layout where a
  physical keyboard is the scenario.

## Consequences

- `luzvm` exposes host input sources for its virtio-input devices. Spike: crosvm patch 0002 (external input source
  over a named pipe on Windows); A4 moves it into `luz-dev-input` with our device config (pressure, touch major /
  minor, orientation) and LVMP `input.*`.
- The engine's mobile actions use LVMP for input and sensors on built-in devices; ADB stays for app install and
  developer tools, through our own ADB server port, and can be switched off per device.
- `luzarix-agent` (A3) owns layout switching, text fallback, clipboard and props.
