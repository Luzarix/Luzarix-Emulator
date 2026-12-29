# 0042 — Games: a gamepad of the board, 90 and 120 Hz, key maps in the client

Status: accepted (2026-12-23), being written. LVMP 1.12, `luz-config` 1.4; no new members, both get their meaning.

## Context

`luz-config` has `devices.gamepad` and `display.refresh_hz`, and LVMP has `input.gamepad`, since their first versions. None of
them does anything: every device runs a 60 Hz display, the profile `performance` promises 120 Hz and a gamepad. Games made
for a touchscreen also need the keys and the mouse of a computer turned into touches.

## Decision

### The gamepad

- **A virtio-input device of its own**, `Luzarix Gamepad`, there when `devices.gamepad` is on (profile `performance`). Android's
  own `Generic.kl` knows the standard Linux gamepad, so the image needs no key layout.
- crosvm describes it from a file: its `custom` input device, whose event source on Windows is a pipe like the touchscreen's
  (crosvm patch 0019). `luzvm` writes the description into the device's folder. A further kind of input device needs no
  patch then.
- Names and ranges follow Android's convention, not the wiring of one maker:

  | Part | Linux name | Value in LVMP |
  |---|---|---|
  | A, B, X, Y (bottom, right, left, top) | `BTN_A`, `BTN_B`, `BTN_X`, `BTN_Y` | in `buttons` |
  | Shoulders, sticks pressed | `BTN_TL`, `BTN_TR`, `BTN_THUMBL`, `BTN_THUMBR` | in `buttons` |
  | Select, start, mode | `BTN_SELECT`, `BTN_START`, `BTN_MODE` | in `buttons` |
  | Left stick | `ABS_X`, `ABS_Y` | -1 to 1, down and right are positive |
  | Right stick | `ABS_Z`, `ABS_RZ` | -1 to 1 |
  | Triggers | `ABS_BRAKE` (left), `ABS_GAS` (right) | 0 to 1 |
  | Directional pad | `ABS_HAT0X`, `ABS_HAT0Y` | -1, 0, 1 |

- Linux has names by place for the same codes (`BTN_NORTH`, `BTN_WEST`), but Android's `Generic.kl` reads the codes as letters, and the
  two do not agree on X and Y. So only the letters are taken.
- **`input.gamepad` carries the whole state.** What it leaves out is released or centred, so a lost call heals with the next one.
  Only what changed goes to the guest, in one report. An unknown name is `invalid_params` and changes nothing. Without the gamepad
  the method answers `not_supported` and names the member that switches it on.
- **A state that holds something lasts 3 seconds.** A client that holds a button or a stick repeats the state, once a second is enough;
  otherwise everything is released. A game must not run on because a client crashed or its network went away, and the device
  cannot see that: calls reach it through the service, over one connection for all clients.
- The client reads the real gamepad. The service opens none: which gamepad belongs to which device is what the client's focused window knows.

### The refresh rate

- **`display.refresh_hz` is the mode of the display** for 60, 90 and 120. The guest reads it from the display's EDID, Android's
  composer makes its vertical sync from it, and `display.info` reports it. It is set at the start; `display.configure` with another
  rate answers `not_supported` with the words that the device has to be started again.
- **The size sets a limit.** The display tells its rate as a pixel clock of 16 bits (EDID), so 1080x2400 can have 120 Hz and 2160x3840
  cannot. `devices.create` and `update` refuse such a pair and name the highest rate for the size.
- **30 is a cap, not a mode.** The display stays at 60 Hz and Android renders at most 30 frames a second. Animations and apps
  that count display periods are made for 60 and more.
- The power modes (ADR 0022) keep dividing the mode: a watched device renders at the full rate, an unwatched one on a divisor.
- Frames in the ring, streams and the device window take what comes; a stream still sends at most its own `fps`.

### Key maps

- **The client makes them, the device only sees touches** (or the gamepad). The mapping needs the window's focus, the pointer lock and
  an editor over the picture; the contract stays as it is, and every client can do it its own way.
- The Manager keeps one map for each app as `keymaps/<package>.json` in its settings folder: `{"format": "luz_keymap/1", "package", "name", "items": […]}`.
  Points are fractions (0 to 1) of the upright picture, so a map fits every size of the display.

  | Item | Members | Does |
  |---|---|---|
  | `tap` | `key`, `at` | A finger at `at` while the key is held |
  | `stick` | `up`, `down`, `left`, `right`, `at`, `radius` | One finger pulled from `at` towards the held keys |
  | `look` | `key` (switches it), `at`, `speed` | The captured mouse drags a finger from `at`; the finger is set down again before it leaves the picture |
  | `swipe` | `key`, `from`, `to`, `ms` | A swipe for each press |
  | `button` | `key`, `button` | A button of the gamepad |

- Each item owns a finger, so all of them work at once (the touchscreen has ten). Leaving the window, a turn of the picture or another
  app in front lifts all fingers.
- A key that the map uses is not typed into Android; all others are, as before.

## Consequences

- A device that was started with another `refresh_hz` or `gamepad` keeps them until its next start.
- 120 Hz means up to twice the work for the GPU, and only while somebody watches.
- The gamepad does not rumble: the board has no way back for it. It can come with virtio-input's force feedback events.
- An instrument, no disguise (ADR 0009): the gamepad has the emulator's own name.
- The delay from an input to the picture is measured in the final phase (stage B7); direct output without a client's window comes after it, if the numbers ask for it.
