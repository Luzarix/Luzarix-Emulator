# Luzarix Emulator Manager

Desktop application to create, start and use devices of the Luzarix Emulator — the emulator's own
"player", like the managers of Nox or LDPlayer. Tauri 2 (Rust) with a React + Tailwind interface in the
style of the Luzarix site. It is a client of `luzd`, the per-user service that owns devices and images
(API `lea/1`, [`docs/api.md`](../../docs/api.md)): it shows every device of the user — created here, by `luzctl`
or by another program — and starts the service when it does not run.

- **Devices** — create (name, Android image, screen, processor, memory, network: Wi-Fi / mobile operator / offline;
  the wallpaper is a random one of the image's set), a profile that fills these in, root access, rename, delete,
  start, stop. Devices of other programs carry their creator ("by luzctl"). Starting devices show their start live
  (stage and share). A running device nobody uses says "Idle" (`vm.status` `power.processor`, ADR 0030), asked at most
  every 10 s while the page is in sight; asking does not wake it. From six devices on, the head shows how many are in
  each state (pressed: only those) and a search. Several are chosen with their check boxes, Ctrl or Shift and a press,
  or Ctrl+A: a bar then starts them, puts them to sleep, turns them off or deletes them, one after the other, and says
  what was refused and why.
- **Proxies** (ADR 0049) — the list of proxies the devices use, kept by the service. "Add proxies" takes one or a
  whole list of a provider, one in each line, and says what became of each line; new ones are checked at once, one
  alone before it is added if you like. A row shows the city and the address the internet sees, whether that is like
  the home connection of an Android device or by what not (another system, no UDP, an address that changes by itself),
  the latency, whether UDP goes through ("TCP only" without) and the devices; pressed, the exit shows everything the
  check found, the network's name included. Whose network it is the Manager does not judge. The head counts the
  proxies by state (working, home-like, not working), shows only one of them and has a search. The service that tells
  the exit address can be chosen beside "Check all". A proxy can be checked, given a new exit address by the
  provider's rotation link, edited, used on devices and deleted. "Check all" checks what the search shows, eight at a
  time, and can be stopped. A deleted proxy leaves stopped devices with a direct connection, which the question says
  before; one a running device uses is not deleted. "New device" and the device settings (Network) choose from the
  list or take a new address in place; a proxy, and nothing else, can be changed while the device runs. What the last
  check found stands under the field. An address that stands in a device's own configuration goes into the list with
  one click. A device whose proxy is missing or cannot be read does not start; the message says so and leads here.
  Passwords and rotation links are never shown again. Without `proxies.list` in the service the page is not there and
  a device has its own address as before.
- **Device settings** — from a device's menu: hardware, graphics, network and proxy, look, power, and
  "Advanced", the whole configuration ([`docs/config.md`](../../docs/config.md)) as JSON. A member left at the
  profile's default stays out of the configuration. The service judges it; its refusal is shown with the member
  it names. Saving needs the device stopped and applies at the next start; the Manager never stops it itself.
  "Save to file" writes a `*.luz.json` without the proxy's user and password, a proxy of the list (another computer
  does not have it) and the SIM's number;
  "Load from file" only fills the dialog until it is saved.
- **Time zone** (`time_zone`, ADR 0053) — in "New device" and in the device settings, Network. "Automatic" says what it
  means for this device: the zone of its proxy's exit, the one the mobile network tells, this computer's, or that it is
  not known before the proxy is checked. Else one of the list, with a search by city, country or offset; a chosen zone
  that differs from the proxy's place is pointed out. Hidden with a service that has no list of proxies.
- **Profiles and root** — the numbers of Minimal, Automation, Testing and Performance come from the service
  (`profiles.list`); the Manager keeps none, and a service without the method shows none. "Root access" (on by
  default) can be switched off for images with the feature `root_switch`: `adb root` and `su` then give nothing.
- **Device window** — as on the popular emulators: the title bar, the screen edge to edge, the side bar on the
  right (volume, back, home, recent apps, screenshot, stream, turn off). The window keeps the device's proportions
  while resized (no bars), shows the start live until Android is up, and closes when the device stops. The
  screen never goes dark: the runtime keeps it on (`keep_screen_on`, emulator ADR 0007).
- **Turned picture** — the window turns when Android turns the picture (the screen area swaps its sides around the
  window's centre, inside the monitor's work area) and the mouse, the wheel and the screenshot follow. "Rotate" in the
  side bar turns it by hand (`display.rotate`); a note says when the app in front does not turn. The panel never turns:
  the window draws the upright picture itself (ADR 0035).
- **Clipboard** — a text copied in the device reaches this computer only while the device's window has the focus, and
  never one an app marked as a secret. Ctrl+V sets the device's clipboard and types the text; with no field in focus it
  is only copied. Settings, "Share the clipboard with devices" (on by default). The text is in no log.
- **Sound** — the side bar's "Sound" button opens a strip with the device's volume on this computer, mute, and what its
  apps record: silence, this computer's microphone or a WAV file (ADR 0036). The microphone is used only when chosen,
  the title bar says "Microphone in use" while an app records it, and every start is silence again. Android's own volume
  keys stay beside it. Turning, clipboard and sound need an image and a runtime pack that have them.
- **Cameras** — the side bar's "Camera" button (video icon) opens a strip with what the device's back and front camera
  show: the test picture, a webcam of this computer (listed when the strip opens), a picture or a video ("Repeat", on by
  default); only one strip is open at a time (ADR 0038). The webcam is used only when chosen: a dot on the button while
  no app uses a camera, "Webcam in use" in the title bar while one does; every start is the test picture again. An image
  without the feature has the button disabled ("needs a newer Android image").
- **Restarts and limits** (ADR 0046) — device settings, Power: "Start again after a failure" (on) and "Restart when it
  stops answering" (off). The messages say why a device ended (graphics card reset, virtual machine failure, no
  answer); a card shows the service's notice when more devices run than the computer runs well. Settings, "How many
  devices this computer runs": for each profile the size a device gets, how many run at once and what limits it
  (`host.check` `limits`; "Check again" also measures the disk).
- **Size of a new device** — processor and memory stand at "Automatic", with the size beside it ("Automatic: 4 cores"): the size the service gives a device of the
  profile on this computer (ADR 0046). Only what you choose yourself is written into the new device; its data size is
  the profile's.
- **Sleep and snapshots** — a running device can sleep with its apps open and be woken later ("Start from scratch"
  drops what it slept with). Snapshots keep a device under a name, to load as often as you like. A running Android
  is saved with processor graphics only; a stopped device in any mode.
- **Stream formats** — H.264 by default, which every player shows; HEVC, AV1 or "Automatic" when your server and your
  viewers take them and the graphics card can encode them. A running device's settings say which video formats the
  graphics card decodes for its apps.
- **Your own system image** — "Import image", "Import file…" also takes a system image alone (`.img`, `.gz`, `.zip`, such as a GSI)
  and asks which installed image it goes over. The card says what it is made of and what is missing; without the
  Luzarix agent its devices have no app installing, file drop or key maps, and cannot be prepared for fast start.
- **Diagnostic file** — from a device's menu, the menu under its name in its window, or the message about a failed
  start: one file with the logs, settings and versions for a report, with passwords, proxies and your user name
  hidden. A trace of Android and the memory of a crash are added only when you ask.
- **Gamepad** — a controller of this computer with the standard layout plays in the window of a device that has a
  gamepad (`devices.gamepad`, ADR 0042); a sign in the side bar shows that it is passed on. It is read only while the
  window is in front, sent when it changes, and released when the window loses the focus.
- **Key maps** — the side bar's "Key map" button opens a strip with the app in front and the switch of its map: keys and
  mouse buttons become touches (tap, stick, swipe), a captured mouse (look, Esc frees it) or gamepad buttons. "Edit"
  places the items on a still picture of the screen; "Export" and "Import" take a map to and from a file. Maps are
  `keymaps/<package>.json` (`luz_keymap/1`) in the settings folder. Keys of a map that is on are not typed; the app in
  front is read from the device's UI tree every two seconds while a map is on or its strip is open.
- **Drop files on the device window** — an APK is installed (`base.apk` with its `split_*.apk` as one app), any other
  file is copied into the device's Download folder; a frame says which while the files hang over the window, a strip at
  the lower edge shows the progress with "Cancel" and how it ended. "Install app…" in the side bar opens a file dialog.
  Needs an image whose agent can do it (ADR 0032).
- **Over the screen** — the screen is a native surface above the web view, so nothing is shown on top of it: the label
  of the side bar button under the pointer is in the title bar, and every message of the window goes into the strip
  below the screen.
- **Stream the screen** — the device window's side bar sends the screen to a WHIP server the user names (MediaMTX,
  Janus, a cloud ingest; token, frame rate and bitrate optional) through the service (`stream.*`, emulator ADR 0023);
  while it runs the button glows and tells the frames sent and the delay to the network; a click stops it. The
  stream ends with its device and with the manager. "With sound" sends what the device plays too (ADR 0043); it is off
  for a device without sound, with the reason, and the button's label says whether the sound is in.
- **Images** — the Android images installed in the images folder (`pack.json` of the emulator's image pipeline).
  "Prepare for fast start" does an image's first boot once for its next devices (`images.prepare`, ADR 0029): stage
  and share, "Cancel"; then date and size, "Prepare again", "Delete prepared disk". A preparation another program runs shows from
  its next report; closing the Manager ends the one it asked for. The create dialog then offers "Start from the
  prepared disk" (on by default), and such a device's card says "Prepared". All of it is hidden with a service
  that lacks `images.prepare`.
- **Your own images** (on the Images page; [`docs/recipe.md`](../../docs/recipe.md), ADR 0033) — "New recipe…"
  writes the example of `docs/examples/recipe` into an empty folder, "Open recipe…" takes a folder; either shows what
  `layers.check` says (refusals with their lines, warnings, what the layer will hold, scripts named as run as root),
  with "Check again", "Open folder", a name, an image and "Build" with its progress and "Cancel". Below, the built
  layers with their Android, date, size and use; "Create a device" opens the create dialog with the layer chosen (it
  can also be chosen there). Delete asks; the service refuses it while a device uses the layer.
- **Settings** — the data folder (shown), the images folder with its own "Save", stopping devices on close and sharing
  the clipboard, which hold as soon as they are switched, and whether devices can start. "Defaults" is there only while
  something differs from them.
- **Access from other computers** (Settings, off until switched on; `access.*`, emulator ADR 0031) — "Only this
  computer" or "My network" (port 7440, always TLS) and the web pages that may connect; then the address and the
  certificate's SHA-256 to copy, "Show certificate file", tokens (added tokens are shown once, last use, connected
  now, "Remove") and "Switch off". A new token gets its level (Control, chosen first, View or Manage) and, below
  Manage, the devices it is for (none chosen: all); the list shows both (ADR 0044). "Screens may be streamed to"
  names the servers View and Control tokens may send a screen to besides their own computer. The Manager opens no port in the Windows firewall: allow it yourself. Hidden with
  a service that lacks `access.set_network`. The token is in no log and is not kept by the Manager.
  A certificate of your own (`network.certificate`, `network.key` of `settings.json`) is not kept by the switch: set
  it in the file instead.
- **Google services** — the user brings a package of Google apps once (Settings; the emulator never ships one,
  ADR 0012); a new device may get it ("Google services"), and its menu offers the registration Google asks of a
  device that is not Play Protect certified: the device id to copy and Google's page. Apps that need Play Integrity
  do not run.

## How the screen works

The VM publishes every frame of the display into a shared-memory ring on the host (`lfr/1`,
[`docs/frames.md`](../../docs/frames.md), ADR 0006). The device window draws that ring on a native surface of
its own — a child window with a D3D11 swap chain placed over the web view — straight from the shared
memory: no encoding, no copy through the web view, no work in the guest. A still screen draws nothing.
The same child window takes the input and sends it to the device over its control protocol (LVMP), on the
device's own endpoint that the service names (`device.endpoint`) — the lowest latency.

| Input | Device |
|---|---|
| Left button, drag | Touch, swipe |
| Wheel | Swipe (scroll) |
| Right button · Esc | Back |
| Middle button | Home |
| Typing, Ctrl+V | Text (any language with the image's agent, else Latin letters, digits, symbols) |
| Enter, Backspace, Delete, Tab, arrows, Home / End, Page Up / Down | The same keys |
| Keys and mouse of a key map that is on | Its touches and gamepad buttons |

## Layout

```
src-tauri/src/
  service/     the link to luzd (calls, its events → window events, the devices' LVMP events, the shapes
               the interface uses)
  library/     the manager's members of settings.json (the service's own members of the file are kept)
  runtime/     the control thread of a running device (input and actions over LVMP)
  lvmp/        client of the control protocol (the endpoint the service names)
  screen/      the native screen: mapping (pure), windows/ (child window, D3D11 presenter, the shader of a
               turned picture, clipboard, frame: the device window's proportions while resized and turned)
  commands/    what the interface calls (thin)
  prerequisites/  the Visual C++ runtime: the check and the installation the user agrees to
  hypervisor/  switching Windows Hypervisor Platform on and restarting, with the user's consent
  downloads/   the first run: which catalog items get what is missing
  windows.rs   the manager window and the device windows
  diag.rs      the manager's log (<data>/manager.log)
src/
  app/         the manager shell and the window switch (window label `device-<id>` → device window)
  features/    devices, device-settings (also the create dialog's fields), time-zone, proxies, device (window), images, settings, prerequisites, hypervisor, first-run
  shared/      ui (Luzarix components), lib (typed bridge to the commands, plain words, rest), styles (tokens, surfaces, motion)
scripts/       build_wallpaper_thumbs.py (previews of the brand wallpapers), build_installer.py,
               preview/ (pictures of every view with prepared data)
```

The emulator's crates `luz-api-client` / `luz-api` (the service), `luz-config`, `luz-frames` (frame ring) and
`luz-platform` (shared memory) are used from `../../vmm` by path.

## Design

The look follows the Luzarix site, at the size of a tool that stands beside running machines. Dark only.

- **Tokens** (`shared/styles/app.css`): ground, three raised surfaces, text in three strengths, the brand's blue with
  cyan and violet, and the states. Components take colours, shadows and the curve of movement from here, never a loose
  value. Text keeps a contrast of at least 4.5:1 and a control's border 3:1 on every surface it stands on.
- **Surfaces** (`surfaces.css`): height is lightness, with a lit upper edge; what is written into lies deeper than its
  card. A hue always means something: green runs, blue starts, violet sleeps, amber warns, red failed.
- **Parts** (`shared/ui`): `Panel` and `Rows` for a subject and its list, `Segmented` for a few short values,
  `ChoiceCards` for choices that need a sentence, `SwitchRow` for on and off, `Disclosure` for what is rarely needed
  (its line says what is set), `Field`, `Dialog`, `Alert`, `Status`. A few words to choose from are a `Select`; a list
  that is long, or whose lines say more, is a `Picker` with a search. `FilterLine` in a page's head counts the states
  and shows only one. A choice left alone shows its standard as chosen, with the badge "Default". The device window's
  strips are built from `features/device/strip.tsx`.
- **One primary action per view**, in the brand's blue. Controls are reached with the keyboard, show their focus
  and are at least 32 px high; only the device window's side bar gets smaller, in a low window.
- **Waiting** has the form of what comes: `LoadingDevices` has as many places as the list had cards last, so that
  nothing jumps. While a bar floats at the lower edge (`PageBody barred`), the page ends above it.
- **Movement** (`motion.css`): only `transform`, `translate`, `scale`, `rotate` and `opacity`, within 180 ms (the
  light of the planet and of a device's screen takes its time); it tells that something appeared or works, and ends.
  What goes on while work is under way carries `lx-ongoing` and stands still while the window is hidden or not in
  front (`shared/lib/rest.ts`). `prefers-reduced-motion` switches all of it off. Nothing is laid over the device's
  screen, which is a native surface.
- **Words**: English, sentence case, short. Messages of the service pass through `plain()` (`shared/lib/words.ts`).

`python scripts/preview/take_pictures.py --out FOLDER` takes a picture of every view of the built page with prepared data,
without the service or a window, and names texts that do not fit; look at them after a change of the interface.
`--only "proxies*,create-proxy*,device-proxy*"` takes the views of the proxies alone.

## Build and run

Requirements: Node 20+, the Rust toolchain of `src-tauri/rust-toolchain.toml` (MSVC), WebView2 (Windows 11 has it).

```
npm install
npm run app               # development: Vite dev server + the application (set LUZD_EXE to a built luzd)
npm run app:build         # installer (NSIS) with luzd, luzctl and luzvm (needs Python; docs/building.md)
```

Without the dev server: `npm run build`, then `cargo build --features tauri/custom-protocol` in `src-tauri`.
Build output goes to `src-tauri/target`, or to the folder of `CARGO_TARGET_DIR` / an own `src-tauri/.cargo/config.toml`
(not tracked; [`docs/building.md`](../../docs/building.md)).

Checks: `npm run typecheck`, `npm test` (Node 22.18+), `cargo test` and `cargo clippy --all-targets` in `src-tauri`.

Development only: `LUZARIX_MANAGER_DEBUG_PORT=<port>` opens the web views to DevTools clients (debug builds).

## The Visual C++ runtime

The service and its programs need Microsoft's Visual C++ runtime (x64), which no release of ours contains
(ADR 0026). The Manager checks it before it starts `luzd`; when it is missing or too old it says what it would
download and run, and installs it only when the user agrees. The installer offers the same
(`--check-vc-runtime`, `--install-vc-runtime`).

The window needs Microsoft's WebView2 runtime, which Windows 11 has. Where it is missing the installer runs the Manager
with `--install-webview2` before it installs anything: Microsoft's own installer over HTTPS, run only when Microsoft
signed it. Tauri's step for this is switched off, as it downloads without encryption and checks nothing.

## The hypervisor

Devices run on Windows Hypervisor Platform. While the service names it as missing (`virtualization_off`,
`hypervisor_feature`, `hypervisor_idle`), the devices page shows a card above the first run. "Turn on" runs Windows'
`dism.exe /online /enable-feature /featurename:HypervisorPlatform /all /norestart` from the system folder with the
administrator permission Windows asks for, with no shell in between; "Restart now" asks first and runs
`shutdown.exe /r /t 0`. With virtualization off in the BIOS (UEFI) the card only says how to switch it on.

## The first run

While no runtime or no image is installed, the devices page offers to download them from the project's releases
(lea/1 1.8): the runtime pack first, then the newest image it can run. Nothing is downloaded before the button is
pressed; a cancelled or failed download resumes. Without a release to download from, it offers the import of an
own image. A newer pack or image than the installed one is not offered yet.

Whether devices can start is the service's answer (`service.info.problems`, `runtime.list`): the Manager reads no
files of a runtime. What the first run offers to download is told by its card only; other problems are a warning on
the devices page. The operators of a mobile network come from the service too (`network.operators`).

## Defaults

- Data folder: `%LOCALAPPDATA%\com.luzarix.emulator` — the service's (devices, `luzd.log`) and the manager's
  `manager.log`; settings in `%APPDATA%\com.luzarix.emulator\settings.json`.
- Images folder: the one set in the settings, else the service's (`images` in the data folder).
- The service: `luzd` next to the manager, or `LUZD_EXE`. Saving the settings with no device running restarts it.
- ADB: the service gives every device a port of 7100–7299 (`adb connect 127.0.0.1:<port>`); the user's ADB key
  is trusted.
- Closing the manager stops the devices it started (setting "Stop the devices I started", on by default; 12 s
  for Android); devices of other programs keep running. Closing a device window leaves its device running.

## Limits now

- Windows only (the screen surface is D3D11; macOS comes with phase C of the emulator).
- Graphics are software (SwiftShader in the guest): the frame rate is the guest's, 45–50 frames/s while
  scrolling on 2 cores at 720×1280. GPU acceleration is stage B6 of the emulator.
- Text without the image's agent: the board keyboard types the US layout only.
