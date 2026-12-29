# Control protocol `lvmp/1`

LVMP is how the engine backend (`lvb_backend.py`), `luzctl` and tests control one running `luzvm`.
JSON-RPC 2.0 with an LVMP correlation id `request_id`.

- Schema: [`lvmp.schema.json`](lvmp.schema.json) — **generated** from the Rust types in
  `vmm/crates/control/luz-control/src/protocol/`; never edit it by hand. Regenerate:
  `LUZ_WRITE_SCHEMAS=1 cargo test -p luz-control --test schema` (the test fails while the file is out of date).
- The schema carries two tables for validators and clients: `x-lvmp-methods` (method → params and result
  schemas) and `x-lvmp-events` (event → payload schema).
- Reference session: [`../tests/lvmp/sessions/boot-and-snapshot.jsonl`](../tests/lvmp/sessions/boot-and-snapshot.jsonl).

## Versioning

`major.minor`, currently **1.12** (ADR 0004: signal models of A5; ADR 0005: `agent.ui.tree`; ADR 0006: `display.frames`; ADR 0007: `vm.boot_progress`; ADR 0012: `agent.google.id`; ADR 0014: `vm.health`; ADR 0016: `agent.package.*`; ADR 0018: `vm.status` `graphics`; ADR 0022: `vm.power_mode.set`, `vm.status` `power`; ADR 0024: `socks4` upstreams of `net.proxy.set`; ADR 0030: `vm.status` `power.processor`; ADR 0032: `app.install`, `file.put`, `transfer.*`; ADR 0035: `display.changed`, `agent.clipboard_changed`, `turns` of a display; ADR 0036: `audio.*`; ADR 0037: `biometric.*`; ADR 0040: `vm.suspend`, `vm.status` `restored`, `memory` and `problem` of a snapshot; ADR 0045: `agent.trace`; ADR 0041: `vm.status` `video`). A minor version adds methods, events or optional members; a major version is
anything an existing client could break on. Every change of either kind needs an ADR. The client lists the
versions it speaks in `session.hello`; the server picks the highest common one or fails with `incompatible`.

## Transport

| OS | Endpoint | Access |
|---|---|---|
| Windows | named pipe `\\.\pipe\luzarix-vm-<device uuid>` | local only; the pipe ACL grants the current user only |
| macOS | Unix socket `<device folder>/lvmp.sock` | mode `0600` |

- One JSON message per line: UTF-8, terminated by `\n`, at most 4 MiB.
- Several clients may be connected at once (engine, `luzctl`, tests).
- Requests may be pipelined; responses can come in any order and are matched by `id`.
- No ports are opened.

## Session

The first request on a connection is `session.hello`; anything else first fails with `invalid_request`.
The result names the chosen version, the board, the methods this server implements and the events it can send.
A client receives only the events it listed in `session.hello`.

## Envelope

| Member | Request | Response | Notification |
|---|---|---|---|
| `jsonrpc` | `"2.0"` | `"2.0"` | `"2.0"` |
| `id` | number or string, unique among pending requests | id of the request; `null` when it could not be read | — |
| `request_id` | required, 1–64 bytes | echo, when it could be read | — |
| `method` | method name | — | event name |
| `params` | object; omitted (or `null`, or `{}`) for methods without params; omitted reads as `{}` for the others | — | event payload |
| `result` / `error` | — | exactly one of them | — |

`request_id` ties one operation together across the engine journal, `luzvm` logs and the diagnostic bundle.
A retry of the same operation reuses its `request_id`: the server keeps the responses of the last 256 request ids
for 10 minutes and answers a repeated id with the stored response instead of running the method again.

## Errors

`error` is `{code, message, data: {kind, retryable, detail?}}`. Clients branch on `data.kind`, never on `message`.

| Code | `kind` | Retryable | Meaning |
|---|---|---|---|
| -32700 | `parse_error` | no | Not valid JSON |
| -32600 | `invalid_request` | no | Not a valid envelope, or the message is too large |
| -32601 | `method_not_found` | no | Not in this server's method list |
| -32602 | `invalid_params` | no | Params do not match the method schema |
| -32603 | `internal_error` | no | A bug in `luzvm`; see the diagnostic bundle |
| -32001 | `vm_state` | no | The VM state does not allow the method |
| -32002 | `not_supported` | no | The board or the host lacks what the method needs |
| -32003 | `busy` | yes | Another operation holds the resource |
| -32004 | `not_found` | no | No such snapshot, stream, … |
| -32005 | `guest_unavailable` | yes | `luzarix-agent` is not connected |
| -32006 | `timeout` | yes | The operation did not finish in time |
| -32007 | `resource` | no | Host disk space, memory or handles ran out |
| -32008 | `incompatible` | no | Version mismatch: LVMP, snapshot format, image and board |

## Methods (1.12)

Params and results: `lvmp.schema.json`. "Stage" is where the server side is implemented.

| Group | Methods | Stage |
|---|---|---|
| `session` | `hello` | A4 |
| `vm` | `status` (1.8: `graphics` — what the settings ask for, the mode the device runs with, the host GPU, a `fallback` reason; ADR 0018; 1.12: `video` — the formats the computer decodes for apps, or why none; ADR 0041), `pause`, `resume`, `shutdown`, `kill`, `stats` (1.12: what the device's processes take of the host — `cpu.usage_percent` of one core since the last call, `memory.host_resident_mib`; members the VMM does not count are absent), `power_mode.set` (1.9: the render rate — `{mode}` pins `performance` / `balanced` / `eco`, `{mode: null}` returns to automatic; result and `vm.status` `power`: `mode`, `pinned`, `watched`, `floor`, `render_hz`; ADR 0022; 1.11: `processor` — the share of the host's processor the device has now: `usual`, `reduced` or `economy`, less than usual only while it is idle; ADR 0030), `time.sync`; 1.12: `suspend` (saves the running Android for the next start and ends the device as `shutdown` does; `vm.status` `restored` tells what that start made of it, ADR 0040); 1.6: `health` (issues inside Android since the start: ANR, crashes, framework and init service restarts, low memory; and the guest's memory) | A4 (`power_mode.set`: render rate A9, processor share ADR 0030; `health`: ADR 0014) |
| `snapshot` | `save`, `list`, `delete`; `load` and `golden.prepare` answer `not_supported` and name the calls of `lea/1` that do it (`snapshots.load`, `images.prepare`; ADR 0040, [`snapshot.md`](snapshot.md)) | B1 |
| `input` | `touch`, `key`, `text`, `gamepad` | `gamepad`: the whole state each time, with `devices.gamepad` and a pack with `input_from_file`; what is held lasts 3 s unless repeated ([ADR 0042](adr/0042-gamepad-and-refresh-rate.md)); `text`: any language through `luzarix-agent` and the board's input method `luzarix-ime` (`vm_state` when no field has the focus; images without them type ASCII with keys) |
| `display` | `info`, `configure`, `rotate`, `stream.start`, `stream.stop`, `window.open`, `window.close`, `screenshot`; 1.3: `frames` | A4 (`window.*`: B6; `frames`: crosvm patch 0009) |
| `gnss`, `sensor`, `modem` | `gnss.location.set`, `sensor.set`, `modem.sms.deliver`, `modem.call` | A5 |
| `sensor.model`, `battery`, `modem` (1.1) | `sensor.model.set`, `sensor.model.status`, `battery.set`, `battery.status`, `modem.signal.set`, `modem.network.set` | A5 |
| `net` | `proxy.set` (upstream `http`, `socks5`; 1.10: `socks4`; `null`: direct — open connections are closed, nothing goes around the proxy; `not_supported` without the own network stack, ADR 0024), `stats` (bytes, open TCP connections, UDP flows, DNS queries); 1.1: `status`, `conditions.set`, `conditions.status` | A4 (`status`, `conditions.*`: A5) |
| `agent` | `health`, `root.set`, `prop.apply`, `locale.set`, `timezone.set`, `clipboard.get`, `clipboard.set`; 1.2: `ui.tree`; 1.5: `google.id` (the Google Services Framework id of a device with a Google services layer, `null` before its check-in); 1.7: `package.files`, `package.read` (the APKs of an installed app, base64 parts of at most 256 KiB, ADR 0016); 1.12: `trace` (`{duration_ms, categories?}` → `{trace, size_bytes, host}`: a recording of 1 to 60 s with Android's `perfetto`, and the host's side of the same time, as files in the device's folder; answers when it is complete; `busy` while another one runs, `not_supported` with the detail `old_image` on an older image; [`diagnostics.md`](diagnostics.md), ADR 0045) | A4–A6 |
| `app`, `file`, `transfer` | 1.12: `app.install` (APKs of this computer, one app), `file.put` (a file into Download), `transfer.cancel` (ADR 0032; see "Files of this computer") | A1 |
| `audio` | 1.12: `status`, `output.set` (volume and mute on this computer), `input.set` (what apps record) (ADR 0036), `listen` (another program hears the device, ADR 0043; see "Sound") | B4 |
| `camera` | 1.12: `status`, `webcams`, `source.set` (what the back and the front camera show) (ADR 0038; see "Cameras") | B4 |
| `biometric` | 1.12: `touch`, `status` (the fingerprint reader; ADR 0037, see "Fingerprint") | B4 |
| `probe` | `probe` | A4 |

A method the server lists but cannot serve on this board or host fails with `not_supported`. In an image without the Luzarix agent
(a user's own system image, ADR 0047) every method that needs it fails so at once, with the detail `no_agent`; `input.text` still types the characters of a US keyboard.
`gnss`, `sensor` and `modem` cover what the engine's `DeviceControl` needs (`set_location`, `set_sensor`,
`send_sms`, `phone_call`); the snapshot part of `DeviceControl` maps to `snapshot.*`.

## Events (1.12)

| Event | Payload |
|---|---|
| `vm.state_changed` | `state`, `reason?` — with `stopped`: `gpu_lost` when the host GPU was lost under the device (the runtime also writes `exit.json` into the device folder, [ADR 0021](adr/0021-gpu-loss-restart.md)). Any other end nobody asked for has no `reason` here; `exit.json` then says `vm_ended` with the reason for people in `detail` |
| `vm.boot_completed` | `boot_ms` |
| `vm.boot_progress` (1.4) | `stage`, `percent`, `elapsed_ms`, `expected_ms` — on every stage and twice a second until the boot completes |
| `vm.guest_panic` | `message?` |
| `vm.health_issue` (1.6) | `kind`, `process`, `reason?`, `count`, `first_ms`, `last_ms` — an issue whose count changed (ADR 0014); 1.12: `kind` `not_responding` — neither the agent nor ADB's service in the guest has answered (ADR 0046) |
| `agent.health_changed` | `connected`, `version?`, `boot_completed` |
| `agent.clipboard_changed` (1.12) | `characters`, `sensitive` — an app of the device copied something |
| `audio.changed` (1.12) | the state as in `audio.status` — it plays or records now or not any more, or a client changed something |
| `camera.changed` (1.12) | the state as in `camera.status` — an app opened or closed a camera, a client chose another source, or the source has a problem |
| `display.changed` (1.12) | the display as in `display.info` — Android turned the picture |
| `display.stream_stopped` | `stream_id`, `reason` |
| `transfer.progress` (1.12) | `id`, `name`, `percent` — at most twice a second |

## Files of this computer (1.12)

`app.install {files, request?}` and `file.put {file, request?}` take absolute paths on the computer that runs the
device; the runtime reads the files itself, with the rights of the user who runs it. Each call answers when the
work is done, so a client that wants to cancel it names it (`request`) and sends `transfer.cancel {id}` on another
connection, or as a second request on the same one. One installation and one file copy run at a time (`busy`).
Once every byte is on the device and Android installs the app, a cancel has no effect.

- `app.install` takes the APKs of one app (`base.apk` and its splits); the result is `{package, version_name,
  version_code, updated}`. Archives (`.apks`, `.xapk`, `.apkm`) are refused with `not_supported`.
- `file.put` writes into Download and never overwrites: a taken name gets " (2)" before its extension; the result is
  the `name` the file has.

| `data.kind` | `data.detail` | Meaning |
|---|---|---|
| `not_found` | — | No such file; for `transfer.cancel`, no such transfer |
| `invalid_params` | `not_apk` | Not an APK (the name or the first bytes), a path that is not absolute or not a regular file |
| `not_supported` | `archive` | An archive of APKs |
| `not_supported` | `no_agent` | The image has no Luzarix agent (ADR 0047) |
| `not_supported` | `old_image` | The image's agent cannot do this; a newer image is needed |
| `resource` | — | Not enough space on the device |
| `vm_state` | `refused` | Android refused the app; `message` is its reason (`INSTALL_FAILED_…`) |
| `vm_state` | `cancelled` | `transfer.cancel` ended it |

## Rotation and clipboard (1.12)

Frames (`display.frames`, streams, screenshots) and the coordinates of `input.touch` are always the panel's:
`width` × `height` of `display.info`. When Android turns the picture, only `turns` and `rotation` change, and
`display.changed` says so. `turns` counts quarter turns **clockwise** of the picture on the panel, so a client shows
it upright by turning it as many quarter turns **counter-clockwise**, and maps a point (`u`, `v`) of its upright
picture, both 0 to 1 from the top left, to the panel:

| `turns` | Panel x | Panel y |
|---|---|---|
| 0 | `u` | `v` |
| 1 | `1 - v` | `u` |
| 2 | `1 - u` | `1 - v` |
| 3 | `v` | `1 - u` |

`display.rotate {rotation}` turns the picture and keeps it so, as the rotation lock of Android's quick settings does;
`rotation: null` follows the device's sensors again. The result is the display after it: an app that fixes its
orientation, as most home screens do, keeps it.

`agent.clipboard_changed` does not carry the text; `agent.clipboard.get` fetches it (empty: no text). A client that
passes texts on by itself leaves out those with `sensitive` (a password manager marks them), and tells the device only
what the user pastes. `agent.clipboard.set` takes at most 262144 characters and causes no event. All of this needs an
image made after 2026-12-23 and the board's input method, which Android connects once the screen is unlocked; else the
methods fail with `not_supported` or `guest_unavailable` (ADR 0035).

## Sound (1.12)

What Android plays sounds on the default output of the computer that runs the device, with a volume of the device's own
beside Android's. These methods answer with the state (`audio.listen`: see below):

| Member | Meaning |
|---|---|
| `playing` | Android plays something, also while it is muted here; `false` 2 s after the last sound |
| `recording` | An app of the device records |
| `volume`, `muted` | 0 to 100; kept for the next start |
| `input` | What apps record: `silence`, `microphone` or `file` |
| `input_file` | With `file`: its name |

- `audio.output.set {volume?, muted?}` changes what is given.
- `audio.input.set {source, path?, repeat?}` chooses the input, also for a recording that runs. `file` takes the absolute
  path of a WAV file; it is heard from its start by every recording, and silence follows its end unless `repeat` is
  set. `microphone` is the default one of the computer; it is open only while an app records. A client that offers it
  shows `recording`.
- Every start of a device begins with `silence`.

`audio.listen` → `{endpoint, rate, channels, block_frames}`: a program of this computer hears the device too (ADR 0043). The
endpoint is a pipe that only the user can open; it stays for the life of the device, and several programs (16 at most) can
listen at once. They hear what Android plays, before the volume and the mute above.

- A block each 10 ms while something plays, nothing else: `u64` time, `u32` bytes, then the samples; all little-endian. The
  samples are `i16`, left and right in turn: 48000 frames a second, 480 in a block, 1920 bytes.
- The time is that of the block's first sample in microseconds of this computer's monotonic clock, the one of `time_us` in
  the frame ring ([`frames.md`](frames.md)). The times of blocks follow each other exactly until nothing plays for 200 ms.
- A program that does not read in time loses the oldest blocks (200 ms wait for it); nobody waits for it. Nothing is
  written to the pipe by the listener; closing it ends the listening.

`not_supported`: the device's sound is switched off (`devices.sound`), or the runtime pack has no `host_sound`; crosvm
plays by itself then (ADR 0036). Over the network `audio.input.set` and `audio.listen` are refused (`not_permitted`); `stream.start` of `lea/1` with
`sound` is the way to hear a device from another computer.

## Cameras (1.12)

The device's back and front camera both show one source, upright however the device is turned:

| Source | What it is |
|---|---|
| `test_picture` | A moving picture the device draws itself; at every start of the device |
| `webcam` | A webcam of the computer |
| `image` | A picture file (JPEG, PNG, BMP and what else Windows can read), shown whole |
| `video` | A video file without its sound; it begins when an app opens a camera |

`camera.source.set {source, webcam?, path?, repeat?}` chooses it, also for an app that uses a camera now. `webcam` is an `id`
of `camera.webcams`, or the first one when left out; `path` is absolute. A video stays on its last picture unless
`repeat` is set. What cannot be shown is refused with `invalid_params`, and a webcam that is not there with `not_found`.

`camera.status` answers with the state:

| Member | Meaning |
|---|---|
| `ready` | The device's cameras are connected; they are a while before `vm.boot_completed` |
| `back`, `front` | An app uses this camera |
| `source`, `name` | What was chosen; the name of the webcam or the file |
| `problem` | Why it shows nothing now, for example because another program has the webcam; it is tried again every 2 s |

The webcam is on only while an app uses a camera, and 2 s longer. A client that offers it shows `back` and `front`. Every
start of a device begins with `test_picture`.

Needs an image with the feature `camera_source`, else `not_supported` (ADR 0038). Over the network `camera.source.set` and
`camera.webcams` are refused (`not_permitted`).

## Videos of apps (1.12)

`vm.status` `video` says what the computer's graphics card decodes for the device's apps (ADR 0041). It is absent when Android
decodes everything by itself: unless `devices.video_decoding` is on and the image has the feature `video_decoding`.

| Member | Meaning |
|---|---|
| `codecs` | `avc` (H.264), `hevc`, `vp9`, `av1`: what the graphics card decodes; Android decodes every other format. Absent until it has been asked, a few seconds after the start |
| `problem` | Why there is none, or why the process that decodes ended the last time |

## Fingerprint (1.12)

The device has a fingerprint reader on its back; the user has ten fingers, 1 to 10. `biometric.touch {finger}` lays one on
it:

- Android's settings are adding a finger: this one is added, with one touch.
- The lock screen or an app asks for a finger: one that was added opens it, any other is refused.
- Nothing waits for a finger: nothing happens. The call answers at once in every case; the screen shows the rest.

`biometric.status` lists the fingers that were added. Android asks for a PIN, pattern or password before the first one.
The reader gives no signed proof: a key of the key store that needs a finger for every use stays locked.
Needs an image made after 2026-12-23, else `not_supported` (ADR 0037).

## Methods `luzvm` does not serve

The contract names more than one server has to serve: `session.hello` answers with the server's own `methods`, and a
call outside that list fails with `method_not_found`. `luzvm` 0.1.0 does not serve:

| Method | Instead |
|---|---|
| `display.screenshot` | The newest frame of the ring that `display.frames` names ([`frames.md`](frames.md)); `luzctl device <device> screenshot <file.png>` does that |
| `display.window.open`, `display.window.close` | The Manager's window, or a window of your own that reads the ring |
| `display.stream.start`, `display.stream.stop` | `stream.start` of the service ([`stream.md`](stream.md)) |
| `vm.pause`, `vm.resume` | `vm.suspend`, and a start that goes on from there |
| `agent.root.set` | `root` in the device's configuration, for the next start ([ADR 0030](adr/0030-idle-power-and-root-switch.md)) |

## Reserved for minor versions

Names below are reserved; each group is designed and added (minor version + ADR) by its stage.

| Group | Contents | Stage |
|---|---|---|
| `gnss.route.*` | Routes in the runtime (the engine plays them through `gnss.location.set` for now) | A5 / A4 |
| `wifi.*` | Wi-Fi access points with levels (own netstack) | A4 |
| `fault.*` | Fault injection | A8 |
| `dev.*` | `gdbstub.start`, `memory.read`, `registers` (developer mode) | B4 |

## Streams

`display.frames` (1.3) names the shared-memory frame ring of a display (`docs/frames.md`, ADR 0006): raw frames
for local consumers, no encoding.

`display.stream.start` is reserved: encoded pictures come from the service, over WHIP ([`stream.md`](stream.md),
[ADR 0023](adr/0023-screen-stream-whip.md)).

## Recorded sessions

`tests/lvmp/sessions/<name>.jsonl`: the first line is a header
`{"lvmp_session": 1, "lvmp": "1.0", "name", "board", "source"}`, then one entry per message:
`{"t_ms": <ms from the session start>, "from": "client" | "server", "message": {…}}`.

| Test | Checks |
|---|---|
| `tests/contracts/test_lvmp_sessions.py` | Every message against the schema; every result against its method's result schema; rejected requests get a rejection error; nothing is left unanswered |
| `vmm/crates/control/luz-control/tests/sessions.rs` | Client lines decode through the server path, server lines into the typed protocol; round trip; the transcript matches its insta snapshot |
| `vmm/fuzz` target `lvmp_request` | Any bytes: decoding never panics |

From stage A4 the sessions are recorded from a real `luzvm`, and the server's responses to the recorded requests
are compared against insta snapshots (reference answers).

## Security

- The endpoint is local and restricted to the current user; LVMP has no authentication of its own.
- `net.proxy.set` passwords are never logged; logs and the diagnostic bundle mask them.
- `display.screenshot` writes to a host path with the rights of the user who runs `luzvm`.
