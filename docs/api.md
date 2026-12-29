# Service API `lea/1`

`lea/1` ("Luzarix Emulator API") is how programs use the emulator: the Luzarix Emulator Manager, `luzctl`, the
client libraries, the Luzarix Workflow Builder engine and anyone else talk to **`luzd`**, the per-user service that
owns devices and images ([ADR 0010](adr/0010-public-api-and-open-source.md); details of this contract:
[ADR 0011](adr/0011-lea-1-0-contract.md); 1.1: [ADR 0012](adr/0012-layers.md); 1.2: [ADR 0014](adr/0014-device-health.md); 1.3: [ADR 0016](adr/0016-layer-refresh.md); 1.4: [ADR 0018](adr/0018-graphics-choice-and-fallback.md); 1.5: [ADR 0021](adr/0021-gpu-loss-restart.md); 1.6 and 1.7: [ADR 0023](adr/0023-screen-stream-whip.md); 1.8: [ADR 0028](adr/0028-downloads-from-releases.md); 1.9: [ADR 0029](adr/0029-prepared-images.md), [ADR 0031](adr/0031-network-access.md), [ADR 0044](adr/0044-rights-of-tokens.md), [ADR 0033](adr/0033-image-recipes.md), [ADR 0040](adr/0040-saved-states.md), [ADR 0045](adr/0045-diagnostic-bundle-and-traces.md), [ADR 0046](adr/0046-restart-after-failure-and-host-limits.md), [ADR 0048](adr/0048-hevc-and-av1-in-streams.md)). Control of a running device stays LVMP ([`lvmp.md`](lvmp.md)): the API
passes LVMP calls through (`device.call`) and does not copy them.

- Schema: [`api.schema.json`](api.schema.json) — **generated** from the Rust types in `vmm/crates/api/luz-api/`;
  never edit it by hand. Regenerate: `LUZ_WRITE_SCHEMAS=1 cargo test -p luz-api --test schema`.
- The schema carries two tables for validators and clients: `x-lea-methods` (method → params and result schemas)
  and `x-lea-events` (event → payload schema).
- Examples: [`examples/api-create-and-start.json`](examples/api-create-and-start.json),
  [`examples/api-errors-and-force.json`](examples/api-errors-and-force.json),
  [`examples/api-prepare.json`](examples/api-prepare.json), [`examples/api-profiles.json`](examples/api-profiles.json),
  [`examples/api-access.json`](examples/api-access.json), [`examples/api-recipe.json`](examples/api-recipe.json), [`examples/api-diagnose.json`](examples/api-diagnose.json),
  [`examples/api-snapshots.json`](examples/api-snapshots.json) — arrays of
  `{"from": "client" | "server", "message"}`.
- Client libraries: Python ([`clients/python/README.md`](../clients/python/README.md)) and TypeScript for Node 20+
  ([`clients/typescript/README.md`](../clients/typescript/README.md)); the TypeScript types are generated from the schema
  (`npm run generate`).

## Versioning

`major.minor`, currently **1.9** (ADR 0012: layers; ADR 0013: image import; ADR 0014: device health; ADR 0016: layer refresh; ADR 0018: graphics and the host check; ADR 0021: restarts after a lost GPU; ADR 0023: screen streams, their latency in 1.7; ADR 0028: downloads from the releases; ADR 0029: prepared images; ADR 0030: `profiles.list`; ADR 0031: network access; ADR 0033: layers from a recipe; ADR 0040: suspending and snapshots; ADR 0045: `devices.diagnose`; ADR 0046: restarts after a failure and the computer's limits; ADR 0047: own system images; ADR 0050: devices that go with their client); the service speaks 1.0 to 1.9. A minor version adds methods, events or optional members; a major version is
anything an existing client could break on. Every change of either kind needs an ADR. The client lists the versions
it speaks in `session.hello`; the service picks the highest common one or fails with `incompatible`.

## Transport

| OS | Endpoint | Access |
|---|---|---|
| Windows | named pipe `\\.\pipe\luzarix-emulator-<user SID>` | access list grants that user only; remote clients rejected |
| macOS | Unix socket `~/Library/Application Support/Luzarix Emulator/luzd.sock` | mode `0600` |

- One JSON message per line: UTF-8, terminated by `\n`, at most 4 MiB. Requests may be pipelined; responses come in
  any order and are matched by `id`. Many clients may be connected at once.
- No network port is opened unless the user switches "Network access" on.
- **Starting the service.** A client that finds no endpoint starts `luzd --background` (installed next to the client
  programs) and retries for up to 10 s. The service then runs outside of the client's process tree: ending the client by
  force leaves it and the devices alone ([ADR 0050](adr/0050-service-outlives-its-clients.md)). A second `luzd` finds the endpoint taken and exits. The service exits after a quiet
  period (5 minutes by default) with no running device and no connected client; devices keep running when their
  client disconnects, except those started with `stop_with_client`.

## Session

The first request on a connection is `session.hello` `{client, versions, events}`; anything else first fails with
`invalid_request`. `client` is `name/version` (`luzarix-manager/0.2.0`): the name is recorded as the **creator** of
the devices the client creates and as `by` in the events its calls cause. The result names the chosen version,
the service, the client's name, the methods the client may call and the events it can get; over the network also the
level of its token, `rights` (1.9, "What a token allows"). A connection
receives only the events it listed; a device's LVMP events come through `device.subscribe`.

## Envelope

As LVMP ([`lvmp.md`](lvmp.md), "Envelope"), with one difference: `request_id` is **optional**. With it a retry of
the same operation is answered once (the service keeps the responses of the last 256 request ids for 10 minutes)
and the id follows the operation into LVMP and the logs.

## Errors

`error` is `{code, message, data: {kind, retryable, detail?}}`; clients branch on `data.kind`. All LVMP kinds keep
their codes (`lvmp.md`, "Errors"; `vm_state` means the device's state); `device.call` passes LVMP errors through
unchanged. These kinds are the service's own:

| Code | `kind` | Retryable | Meaning |
|---|---|---|---|
| -32009 | `conflict` | no | The name is taken, or the image is used by devices (`detail` says which) |
| -32010 | `force_required` | no | The device was created by another client (`detail` names it): repeat with `force` |
| -32011 | `download` (1.8) | yes | A download failed: the network, the source's answer, a digest or a signature that does not match (`detail` names the address) |
| -32012 | `cancelled` (1.8) | no | The operation was cancelled (`pull.cancel`, 1.9: `images.prepare_cancel`, `layers.build_cancel`) |
| -32013 | `not_permitted` (1.9) | no | Not for a client over the network, or not with its token (`detail` names the method, the message the level it needs; "Network access") |

## Devices

| Member | What |
|---|---|
| `id` | UUID, fixed for the device's life |
| `name` | Unique among the user's devices ignoring case; 1–64 characters, no control characters, no space at either end |
| `labels` | Up to 32 `key: value` pairs a client uses to find its own; keys `[a-z0-9._/-]`, values up to 256 characters |
| `creator` | Name of the client that created it |
| `config` | The device's settings: a `luz-config` document ([`config.md`](config.md)) — hardware, image, network, wallpaper, screen kept on |
| `state` | `stopped` → `starting` → `booting` → `running` → `stopping` → `stopped` |
| `adb_port` | 127.0.0.1 port of its ADB bridge, assigned at creation from the service's range 7100–7299 and kept. Open to every program on this computer while the device runs ([`SECURITY.md`](../SECURITY.md)) |
| `started_by`, `progress`, `boot_ms`, `error` | Who started the running instance; boot progress while `booting`; the last boot's duration; why the last start failed or the device stopped on its own |
| `health` (1.2) | Trouble inside Android since the instance started (LVMP 1.6 `vm.health`): one entry per kind and process, the newest first, at most 32; kept after a stop until the next start ([ADR 0014](adr/0014-device-health.md)) |
| `graphics` (1.4) | How the instance draws (LVMP 1.8 `vm.status` `graphics`): `requested`, `mode` (`gpu`, `host-cpu`, `guest-cpu`), `reason`, the host `gpu`, `fallback` when `auto` found a GPU and could not use it; kept after a stop until the next start ([ADR 0018](adr/0018-graphics-choice-and-fallback.md)) |
| `prepared` (1.9) | `true` when the device started from its image's prepared disk ("Prepared images"); absent otherwise |
| `suspended` (1.9) | `true` while the device is off and its next start goes on from a saved Android ("Snapshots"); absent otherwise |
| `restored` (1.9) | The running instance found a saved state at its start: `{resumed, refused?, ready_ms?}` — Android went on from it, or booted because of `refused` |

A **selector** (`device`) is an id or a name; an id is matched first. Images are selected by `id` (the newest
installed version) or `id@version`.

**Ownership.** `devices.update`, `devices.delete`, `devices.stop`, `devices.kill`, `devices.suspend` and `snapshots.save`, `load`,
`delete` on a device whose creator is another client fail with `force_required` unless the call has `force: true`; the other
client learns of it from the events (`by`). Starting, cloning, reading and `device.call` need no `force`.

## Methods (1.9)

| Group | Method | Params → result | Notes |
|---|---|---|---|
| `session` | `hello` | `HelloParams` → `HelloResult` | First on every connection |
| `service` | `info` | — → `ServiceInfo` | Version, host, data folder, device counts, clients, runtime; 1.8: `images_dir`, the folder images are installed into (one folder per image id), and `problems` `[{id, message}]` — what is missing for devices to start, empty when they can ("Readiness") |
| | `shutdown` | `{stop_devices?}` → `{}` | `busy` while devices run, unless `stop_devices` |
| `host` (1.4) | `check` | `{refresh?}` → `HostCheck` | Rows for people (`hypervisor.present`, `hypervisor.functional`, `vc_runtime` on Windows: the Visual C++ runtime, a system prerequisite ([ADR 0026](adr/0026-releases-on-github.md)), `gpu.vulkan`: `ok`, `warning`, `blocker`, `unknown`) and the typed GPU part: `tier` (`vulkan`, `compat`, `software`), every Vulkan device with its driver and known issue, the one `auto` renders on, the functional check of gfxstream on it; since 1.9 `encoders` (`{codec, name, hardware}`): what a screen can be sent as ([`stream.md`](stream.md)); kept until `refresh` ([ADR 0018](adr/0018-graphics-choice-and-fallback.md)) |
| `images` | `list`, `info` | — / `{image}` → `ImageList` / `ImageInfo` | Installed images; `source` `catalog` or `imported`; 1.9: `made_of` for one made of a user's system image |
| | `import` | `{path, base?, id?, check_boot?}` → `ImageInfo` | A user's image folder or archive ([ADR 0013](adr/0013-image-import.md): layouts, steps); progress events; marked `imported`; 1.1: a test boot, its report in `check`; 1.9: with `base` a system image alone over an installed image ("Own system images"); `invalid_params` says in `detail` what does not fit, `resource` when the disk has no room |
| | `delete` | `{image}` → `{}` | `conflict` while devices use it; 1.9: its prepared disk goes with it, `busy` while it is being prepared; `conflict` while other images are made of it (their ids in `detail`), `busy` while one is being made |
| `layers` (1.1) | `list` | — → `LayerList` | The user's layers ([ADR 0012](adr/0012-layers.md)) |
| | `add` | `{path, name?}` → `LayerInfo` | Builds a layer from a package archive or folder; progress events; `invalid_params` names what the package lacks |
| | `delete` | `{layer}` → `{}` | `conflict` while devices use it |
| | `refresh` (1.3) | `{layer, device, name?}` → `LayerInfo` | A **new** layer: the layer's tree with the newer APKs of its apps that updated themselves on the running `device` (which uses it), allowlist completed again; progress as `layer.add_progress` (`path` = the layer's id, stage `pull` first); `invalid_params` when no app updated itself ([ADR 0016](adr/0016-layer-refresh.md)), 1.9: and for a layer made from a recipe |
| | `check` (1.9) | `{path, image?}` → `RecipeReport` | What is wrong with the recipe in the folder `path`, each with its line, and what its layer would hold; writes nothing ([`recipe.md`](recipe.md)) |
| | `build` (1.9) | `{path, name?, image?}` → `LayerInfo` | A layer from the recipe in `path`; progress as `layer.add_progress` (stage `check` first); `invalid_params` with one refusal per line in `detail`; `busy` while the same folder is being built. Ends with the connection that asked |
| | `build_cancel` (1.9) | `{path}` → `{}` | Cancels a `build` of anybody: its call answers `cancelled`; `not_found` when none runs |
| `devices` | `list`, `get` | — / `{device}` → `DeviceList` / `DeviceInfo` | Every device of the user, every creator |
| | `create` | `{name, labels?, config, prepared?}` → `DeviceInfo` | `conflict` on a taken name; the config is checked before anything is written; `not_supported` with the detail `config.root` when the image cannot switch root off (also on `update`); 1.9: starts from the image's prepared disk when there is one that fits, `prepared: false` asks for the plain image; 1.2: with a `google_services` layer and no vCPU / memory count the device gets 4 vCPU (within the profile's limit) and 4096 MiB (also on `update`); 1.9: on a computer with less than 8 processors or 12 GiB a config without `cpu.count` / `memory.size_mib` gets the smaller ones of `host.check` `limits` written into it |
| | `update` | `{device, name?, labels?, config?, force?}` → `DeviceInfo` | A new `config` replaces the old one whole and needs the device stopped (`vm_state`); 1.9: one that differs in the proxy alone also reaches a running device, whose open connections are closed ("Proxies") |
| | `delete` | `{device, force?}` → `{}` | A running device is stopped first; its folder goes |
| | `clone` | `{device, name, labels?}` → `DeviceInfo` | Source stopped, not suspended (`vm_state`); the copy gets its own identity at its first boot; 1.9: `not_supported` with the detail `no_agent` when its image cannot give it one ("Own system images") |
| | `start` | `{device, cold?, stop_with_client?}` → `DeviceInfo` | Returns once `starting`; 1.9: a suspended device goes on where it was, unless `cold`, which drops that and boots; with `stop_with_client` Android is shut down 15 s after the last connection of a client with this client's name ended ([ADR 0050](adr/0050-service-outlives-its-clients.md)); progress follows as events; `resource` when the computer cannot give the device its memory |
| | `stop` | `{device, force?, timeout_ms?}` → `DeviceInfo` | Clean shutdown; killed after `timeout_ms` (30 s by default); returns once `stopped` |
| | `kill` | `{device, force?}` → `DeviceInfo` | Immediate; returns once `stopped` |
| | `suspend` (1.9) | `{device, force?}` → `DeviceInfo` | Saves the running Android and ends the device; the next `start` goes on from there ("Snapshots"). When it cannot be saved the device runs on |
| | `diagnose` (1.9) | `{device, trace?, memory?}` → `Diagnosis` | One file with the logs, the configuration and the versions of a running or stopped device, secrets hidden ([`diagnostics.md`](diagnostics.md)): `path` on this computer, `files` and `left_out` with the reasons; `trace: {duration_ms, categories?}` records 1 to 60 seconds of a running device first; `memory` adds the minidump of a crash |
| `snapshots` (1.9) | `list` | `{device}` → `SnapshotList` | The device's snapshots, oldest first; `memory`: with the running Android; `problem`: why nothing can start from it |
| | `save` | `{device, name, force?}` → `SnapshotInfo` | Keeps the device as it is under `name`, in place of an earlier one of that name; a running device stands still meanwhile and goes on |
| | `load` | `{device, name, force?}` → `DeviceInfo` | Puts the device back; what it has now is gone. A running device ends for it and starts again |
| | `delete` | `{device, name, force?}` → `{}` | `not_found` when there is none |
| `device` | `call` | `{device, method, params?}` → LVMP result | One LVMP method of a running device (`vm_state` otherwise) |
| | `subscribe` | `{device, events}` → `{}` | The device's LVMP events this connection receives as `device.event`; replaces the earlier list |
| | `endpoint` | `{device}` → `{lvmp, lvmp_versions}` | The device's own LVMP pipe or socket, for the lowest latency |
| `stream` (1.6) | `start` | `{device, url, token?, fps?, bitrate_kbps?, codec?, sound?}` → `StreamInfo` | The running device's screen, and since 1.9 with `sound: true` what it plays ([ADR 0043](adr/0043-sound-in-streams.md)), to a WHIP server ([`stream.md`](stream.md)); `vm_state` when it is not running; `not_supported` with the detail `sound` when it gives no sound, with `codec` when the named codec (1.9: `auto`, `h264`, `hevc`, `av1`, [ADR 0048](adr/0048-hevc-and-av1-in-streams.md)) needs an encoder this computer does not have; the stream ends with this connection or the device |
| | `stop`, `list` | `{stream}` → `{}` / — → `{streams}` | Ends a stream / every stream of the service with `frames` sent |
| `catalog` (1.8) | `list` | `{refresh?}` → `Catalog` | The newest release's verified catalog ("Downloads"); kept until `refresh`; `download` when the source cannot be read |
| `images` (1.8) | `pull` | `{image, version?}` → `ImageInfo` | Downloads, verifies and installs a catalog image; returns once installed (`image.added`); an installed version is returned as it is; `busy` while the same item is pulled; `conflict` when a running device uses an older version of it |
| `images` (1.9) | `prepare` | `{image, again?}` → `ImageInfo` | Does the image's first boot once for its next devices ("Prepared images"); returns once the disk is kept; a prepared image is returned as it is unless `again`; `busy` while it is being prepared; `not_supported` when the image does not start, `timeout` when it does not in 10 minutes or does not power off, `resource` without room on the disk or without enough free memory, `cancelled` |
| | `prepare_cancel` | `{image}` → `{}` | Ends a running preparation; its call fails with `cancelled`; `not_found` when none runs |
| | `prepared_delete` | `{image}` → `{}` | Deletes the prepared disk; devices made from it stay; `not_found` without one |
| `runtime` (1.8) | `list` | — → `{runtimes, in_use?}` | Installed runtime packs (`RuntimeInfo`: `id`, `version`, `path`, `size_bytes`, `installed_at_ms`, `in_use`), newest first; `in_use` `{origin, path, version?}`: the pack devices start with now |
| | `pull` | `{version?}` → `RuntimeInfo` | The catalog's runtime pack for this host (its newest without `version`) |
| `profiles` (1.9) | `list` | — → `{profiles}` | The profiles a configuration can name, smallest first: `{id, cpu_limit, defaults}`; `defaults` has the configuration's own members (`cpu`, `memory`, `display`, `gpu`, `power_mode`, …) and can be shown or written into a `config` as it is ([ADR 0030](adr/0030-idle-power-and-root-switch.md)) |
| `pull` (1.8) | `cancel` | `{item}` → `{}` | Ends a running pull (`item` as `pull.progress` names it); the pull's call fails with `cancelled`; `not_found` when none runs |
| `network` (1.8) | `operators` | `{country?}` → `{countries}` | The mobile operators a device's SIM can be of, by country name: `{country, name, operators: [{numeric, name, technologies}]}` — `country`, `numeric` and one of `technologies` are `luz-config` `network.country`, `operator`, `generation`; the public networks a device without a named operator gets one of; `not_found` for a country without any |
| `proxies` (1.9) | `list` | — → `{proxies}` | The user's proxies (`ProxyInfo`), in the order they were added, with the devices that use each and what its last check found ("Proxies") |
| | `add` | `{url, name?, rotate_url?}` → `ProxyInfo` | `conflict` with the id when the same proxy, its password included, is in the list |
| | `import` | `{text, kind?}` → `{added, skipped}` | One proxy per line; `skipped` `[{line, reason, listed?}]` says why the other lines gave none. `kind` is that of the lines that name none; absent: `http` |
| | `update` | `{proxy, url?, name?, rotate_url?}` → `ProxyInfo` | What is absent stays, also the password when `url` has the same host and user name and none; an empty `name` or `rotate_url` goes. Running devices change over at once; when one refuses, nothing is kept |
| | `delete` | `{proxy, detach?}` → `{}` | `conflict` with the ids of the devices that use it; with `detach`, stopped ones connect directly from then on |
| | `check` | `{proxy}` or `{url}` → `ProxyCheck` | Whether a device would reach the internet through it. A proxy that does not work is a result (`ok: false`, `error`); `not_supported` with the detail `runtime` when the runtime pack is older than checks |
| | `rotate` | `{proxy}` → `ProxyCheck` | Opens the proxy's rotation link, waits until the proxy answers again and checks it; `not_supported` with the detail `rotate_url` without a link |
| `access` (1.9) | `list` | — → `{network, tokens}` | Whether and how the service listens on the network, or the `problem` that keeps it off; the tokens by name with their last use and `connections` ("Network access") |
| | `add` | `{name, rights?, devices?}` → `{name, token, created_at_ms, rights, devices?}` | A token for one program or computer; `rights` (`view`, `control`, `manage`; absent: `manage`) and `devices` (ids; absent: all) say what it allows and never change ("What a token allows"). **The only answer with the token**: it is not kept, a retry with the same `request_id` gets `conflict` |
| | `remove` | `{name}` → `{}` | The token stops working and its connections end at once |

## Events (1.9)

| Event | Payload |
|---|---|
| `device.added` | `DeviceInfo` of a created or cloned device |
| `device.updated` | `DeviceInfo` after a change of name, labels or config |
| `device.state` | `device`, `state`, `by?`, `boot_ms?` (with `running`), `error?` (with `stopped` after a failure); 1.5: `cause?` (with `stopped` on its own for a known cause: `gpu_lost`; 1.9: `vm_failed`, `not_responding`, see "Starting again") and `restart?` `{attempt, of, after_ms}` (with the `starting` the service begins on its own after such an end, `by` absent; at most 3 in 30 minutes for all causes, [ADR 0021](adr/0021-gpu-loss-restart.md), [ADR 0046](adr/0046-restart-after-failure-and-host-limits.md)) |
| `device.boot_progress` | `device`, `stage`, `percent`, `elapsed_ms`, `expected_ms` — LVMP 1.4 `vm.boot_progress`, on every stage and twice a second |
| `device.health` (1.2) | `device`, `issue` — an issue of a running device whose count changed (LVMP 1.6 `vm.health_issue`, ADR 0014) |
| `device.graphics` (1.4) | `device`, `graphics` — once per start, when the service learns how the instance draws; clients show `graphics.fallback` as a notice |
| `device.removed` | `device`, `by` |
| `device.event` | `device`, `event`, `params` — an LVMP event of a subscribed device |
| `image.added` | `ImageInfo` of an installed or imported image |
| `image.removed` | `id`, `version`, `by` |
| `image.import_progress` | `path`, `stage` (`check`, `copy`, `index`; 1.1: `boot`; 1.9: `unpack`), `percent` — at most twice a second |
| `layer.added` (1.1) | `LayerInfo` of a built layer |
| `layer.removed` (1.1) | `id`, `by` |
| `stream.state` (1.6) | `StreamInfo` when a stream's state changes: `connecting`, `live`, `ended` with `reason` (`stopped`, `client_gone`, `device_stopped`, `server`, `error`) and `error`; since 1.7 `latency` (`p50_us`, `p95_us`, `frames`): a frame's publication in the ring → its hand-over to WebRTC, over the last 64 frames (also in `stream.list`); since 1.9 `codec`, `sound`, and an event of its own when it becomes `false` with `sound_error` (the server refused the track) |
| `layer.add_progress` (1.1) | `path`, `stage` (`read`, `build`, `check`), `percent` — at most twice a second |
| `pull.progress` (1.8) | `item` (`<id>@<version>`), `kind` (`runtime`, `image`), `stage` (`manifest`, `download`, `unpack`, `install`), `percent`, `bytes`, `total` — at most twice a second and on every stage change |
| `image.prepare_progress` (1.9) | `image`, `version`, `stage` (`boot`, `settle`, `stop`, `keep`), `percent` (of the stage) — at most twice a second and on every stage change |
| `image.updated` (1.9) | `ImageInfo` when a preparation ended, with a disk or without, or the prepared disk was deleted |
| `proxy.changed` (1.9) | `{}` — the list of proxies or a check in it changed: ask `proxies.list` again |

## Proxies (1.9)

The service keeps a list of up to 2000 proxies ([ADR 0049](adr/0049-list-of-proxies.md)). A device uses one by its id, `network.proxy_id`
in its configuration ([`config.md`](config.md)), so a changed address or password is changed in one place.

- **Lines of `import`**: `kind://[user:password@]host:port`, `host:port`, `host:port:user:password` or `user:password@host:port`, with
  `http`, `socks4` or `socks5` as the kind. Empty lines and lines that begin with `#` are left out. In a line with a kind, percent signs are read as
  in a URL; in the other forms everything is taken as it stands. A line adds none when the list has the same proxy with the same user and password.
- **Passwords and rotation links go in and never come out**: `ProxyInfo` has `has_password` and `can_rotate`. They are sealed for this
  user on this computer in `<data>/proxies/proxies.json`; elsewhere the entry says so in `problem`, and its password has to be given again.
- **Nothing goes around a proxy.** A device whose proxy was deleted by hand, or whose password does not open, does not start: `not_found` or
  `resource` with the detail `config.network.proxy_id`. Its configuration has either `proxy` or `proxy_id`; both are `invalid_params`.
- **Each start takes the proxy as it is then**, also one that goes on from a saved Android. A device that runs gets a changed proxy at once.
- **A check** opens a connection through the proxy as a device would, to `1.1.1.1`, or `8.8.8.8` when that is not reached: `latency_ms` is its time,
  `exit_ip` and `country` are what the internet sees, `udp` says whether QUIC and calls work (`socks5` only). It takes up to 20 seconds; eight run at
  once, more wait. A check costs a little of the proxy's traffic, so none is made without a call.
- **What sites see of the exit** ([ADR 0052](adr/0052-what-sites-see-of-a-proxy.md)): `city` with its `location`, `time_zone` and `network` from `ipinfo.io`, `system` (`linux`, which Android
  is too, `windows`, `apple`) from the TCP handshake `tls.peet.ws` or `tcpip.incolumitas.com` shows. All are asked through the proxy, see only its exit, and are left out when they
  do not answer; for an exit address that stayed they are not asked again. `exit_lasts_s` is the shortest time after which checks saw the exit address
  change without `rotate`; 0: each connection has another one.
- **`service`** of `check` and `rotate` is an `https://` address that answers with the address of its caller (`https://api.ipify.org/`, `https://icanhazip.com/` or one of
  your own). It then decides whether the proxy works, instead of `1.1.1.1`, and nobody else is asked for that.
- **`rotate`** is for mobile proxies whose provider gives a link for another exit address. The link is opened from this computer, not through the
  proxy; the answer is a check made after it, within two minutes.

## Downloads (1.8)

Runtime packs and images come from the project's GitHub releases ([ADR 0026](adr/0026-releases-on-github.md),
[ADR 0028](adr/0028-downloads-from-releases.md); formats: [`packs.md`](packs.md)). The service reads the newest
release's signed `catalog.json` from the setting `download.source` (`settings.json`; default the repository's release
downloads), then for a pull the item's signed manifest and its files — compressed (zstd), parts joined, every file
checked against its SHA-256 while it streams — into a staging folder it renames into place. Nothing is used unless a
trusted key signed the catalog and the manifest (the project's key, compiled in; `download.trusted_keys` adds keys).

| `Catalog` member | What |
|---|---|
| `source`, `release`, `channel`, `fetched_at_ms` | Where it came from; the release's version; `dev` or `stable`; when it was downloaded |
| `items[]` | `kind`, `id`, `version`, `description?`, `os?` (runtime), `arch`, `android?`, `api_level?`, `requires_runtime?` (images), `size_bytes` (installed), `download_bytes`, `installed` |

A first run without a runtime or an image: `catalog.list` → `runtime.pull` → `images.pull` of the item the client
offers (the newest image whose `requires_runtime` the runtime meets), showing `pull.progress`; `pull.cancel` stops it
and a later pull of the same item resumes what was downloaded. A pull belongs to the connection that asked for it: when
that connection ends, the pull stops the same way.

**Which runtime pack devices start with** (`runtime.list` `in_use`): the one the setting `crosvm` names (`origin`
`settings`), else a development checkout's own build (`development`), else the newest installed pack (`installed`). It is
looked up at every start, so a pulled pack serves the next start without a restart of the service; a running device
keeps the pack it started with. Images are installed into the setting `images_dir`, by default `<data>/images`.

## Readiness (1.8)

`service.info` `problems` lists what keeps devices from starting; empty means they can start, and
`host.hypervisor_ready` says the same in one member. `host.check` looks closer at the computer itself: it runs a virtual
machine for a moment and asks for the graphics and the Visual C++ runtime.

| `id` | Missing | What a client offers |
|---|---|---|
| `runtime_program` | The device runtime `luzvm` next to the service | Install the programs again |
| `runtime_pack` | The runtime pack, or the one the settings name | `runtime.pull`, or a correct setting |
| `images_folder` | The folder of the images | `images.pull` or `images.import`; both create it |
| `virtualization_off` (1.9) | The processor's virtualization, switched off in the computer's firmware | How to switch it on in the BIOS (UEFI): Intel VT-x, AMD SVM |
| `hypervisor_feature` (1.9) | Windows' optional feature "Windows Hypervisor Platform" | To switch it on, with the administrator's consent; then a restart |
| `hypervisor_idle` (1.9) | A running hypervisor, although the feature is there | A restart; when it stays, the hypervisor is switched off for the start of Windows: `bcdedit /set hypervisorlaunchtype auto` as administrator, and a restart |

`message` is for people; an unknown `id` is shown by its message.

## Starting again and the computer's limits (1.9)

A booted device that ended by a failure is started again by the service: `gpu_lost`, or `vm_failed` (a process of the
virtual machine, or the runtime that runs it, ended with an error or crashed). Android switching itself off or restarting itself, an end during the boot
and everything a client asked for are no failures. With `recovery.when_frozen` in the configuration a device that answers
nothing for 60 seconds is ended and started again too (`not_responding`); every device reports that as the health issue
`not_responding`, whatever the setting. The pauses are 5, 15 and 45 seconds, at most 3 starts in 30 minutes; a client's
start, stop or kill drops a pending one. The files of each failed run are kept in `failed/<time>/` of the device folder,
3 of them ([ADR 0046](adr/0046-restart-after-failure-and-host-limits.md)). Sessions older than 1.9 see such a stop without
`cause`.

`host.check` `limits` says what this computer has (`memory_mib`, `processors`, `performance_processors?`,
`data_free_mib`, `disk_write_mib_s?`) and, for each profile, the size a new device gets (`cpus`, `memory_mib`), how many
run at once before the computer gets slow (`fits_at_once`) and what runs out first (`bound_by`: `memory`, `processor`,
`graphics_memory`, `disk`). It is calculated from a table of measured costs; only `refresh: true` measures the disk's
writing speed (128 MiB, at most 2 s, the file is deleted). Starting more devices than fit is not refused: `DeviceInfo`
then has `notices` `[{kind: "host_is_full", message}]`, which go with the running instance.

## Network access (1.9)

A program on another computer, or a web page of the user's own, uses the same API through a WebSocket
([ADR 0031](adr/0031-network-access.md): threats, limits, and what is not protected against). It is **off** until the user
switches it on. **Whoever has a token has what it allows**, and with the level `manage` that is everything the devices have:
screens, accounts, files, their proxy's password. Give one to each program, with the least it needs ("What a token
allows"), and remove it when it is no longer used.

**Switching it on**: `luzctl access on 192.168.1.20:7440` and `access off`, or the method `access.set_network` with the members
below. It works at once, ends the network connections there are, and is kept in the member `network` of `settings.json`. When it
cannot be done (a port in use, a wrong value), the error says why and everything stays as it was. The member can also be
written by hand; it is read when the service starts. `luzd --listen <address:port>` replaces `listen` at the start.

| Member | What |
|---|---|
| `listen` | IP address and port: `127.0.0.1:7440` for this computer only, `192.168.1.20:7440` for the network of that address |
| `tls` | `true`: TLS on loopback too. Every other address always has it; `false` there is an error |
| `certificate`, `key` | PEM files of a certificate of your own, both or neither; without them the service makes one |
| `origins` | Web pages that may connect, as browsers name them: `["https://panel.example"]`. Programs send none and need none |
| `hosts` | Names of this computer that clients use (`["pc.example"]`). Addresses and `localhost` need no entry |
| `stream_hosts` | Host names or addresses, without a port, where tokens below `manage` may send a screen (`["media.example", "192.168.1.40"]`); the client's own address needs no entry |

A wrong member in the file keeps the network off; `luzctl access list` shows why. While the service listens it does not exit by itself.
**The firewall is yours**: the service opens no port in it. For another computer, allow the port for incoming connections on
the private network only; do not forward it from the internet, use a VPN for that.

**Tokens**: `luzctl access add laptop --rights control` prints the token once; `access list` and `access remove laptop` do the
rest. They work on the computer of the service only.

**Connecting**: `wss://<address>:<port>/lea/1`, or `ws://` on loopback without TLS. One JSON-RPC message per text frame, at most
4 MiB, everything else as on the pipe; `session.hello` within 10 seconds.

- The token goes into the header `Authorization: Bearer <token>`. A browser cannot set it and offers two subprotocols
  instead: `new WebSocket(address, ["lea.1", "lea.token." + token])`; the service answers with `lea.1`. Never put it into the address:
  an address with a query is refused.
- **Check the certificate before anything is sent.** With the service's own one, either compare the SHA-256 of the certificate
  (DER) with `certificate SHA-256` of `luzctl access list`, or trust exactly the file it names, copied to the client, and ask
  for the name `luzarix-emulator` in it. Switching the check off gives the token to anybody in between. The own certificate
  does not run out; to replace it, delete `certificate.pem` and `key.pem` in `<data>/access` while the service does not run.
- Browsers accept the own certificate only after it was made trusted on their computer; for a page, a certificate of a
  known authority is simpler.
- Before the session: status 400 (not a proper request), 401 (no valid token; later with every wrong one), 403 (page or host name
  not allowed), 404 (another path). In the session the close codes are 1002, 1008 (no `session.hello` in time) and 1009
  (message too long). A connection closed without a word was one too many.
- The service sends a ping every 30 s; a client that sends nothing for 90 s, not even the answers to them, is gone.
- At most 32 calls of one connection run at once (`busy`).

### What a token allows

`access.add` gives a token a level and, if wanted, the devices it is for ([ADR 0044](adr/0044-rights-of-tokens.md)). Both stay
as they are for its life; whoever needs others makes another token. Each level has everything of the one before.

| `rights` | Methods | LVMP methods in `device.call` |
|---|---|---|
| `view` | `service.info`, `host.check`, `devices.list`, `get`, `device.call`, `device.subscribe`, `stream.*`, `images.list`, `info`, `layers.list`, `runtime.list`, `profiles.list`, `network.operators` | What reads a state: `vm.status`, `stats`, `health`, `snapshot.list`, `display.info`, `sensor.model.status`, `battery.status`, `net.stats`, `status`, `conditions.status`, `agent.health`, `audio.status`, `camera.status`, `biometric.status` |
| `control` | `devices.start`, `stop`, `kill` | Work in the device: `input.*`, `agent.clipboard.*`, `agent.ui.tree`, `agent.package.*`, `agent.google.id`, `agent.locale.set`, `agent.timezone.set`, `display.configure`, `display.rotate`, `gnss.*`, `sensor.*`, `modem.*`, `battery.set`, `net.conditions.set`, `biometric.touch`, `vm.pause`, `vm.resume`, `vm.time.sync` |
| `manage` | Everything else a client over the network may call: create, change, clone and delete devices, `proxies.*`, images, layers, downloads | Everything else: `vm.kill`, `vm.shutdown`, `vm.power_mode.set`, `net.proxy.set`, `agent.root.set`, `agent.prop.apply`, `audio.output.set`, `probe` |

- `session.hello` lists what this token may call and which events it gets, and names its level in `rights`. Anything else
  answers `not_permitted` with the level it needs.
- **With `devices`** (ids, `view` or `control` only) no other device exists: it is in no list, count or event, and its id or name
  answers `not_found`. What is about all devices or none (images, layers, downloads, profiles, proxies) is `not_permitted`.
- **Below `manage`**
  - the user name and the password of a proxy are left out of configurations, events and errors, folders of this computer
    are empty (`data_dir`, `images_dir`, `path`) or `…` inside a message, and the `url` of a stream ends after its host and port;
  - `force` and the `refresh` of `host.check` are not permitted;
  - `devices.stop` and `devices.kill` end only a device that this token started since the service runs, whatever name the client gives
    itself;
  - `stream.start` sends to the client's own address (`localhost` counts for a client on this computer) or to a host of `stream_hosts`.
    A name of the list is looked up once, and the stream talks to that address alone: redirects are not followed, and the media
    server's candidates at other addresses are not used. Such a client has at most 32 streams and stops only its own.
- `view` protects a device, not what its screen shows: a password that is typed there is seen by whoever watches.
- A client behind a tunnel or a proxy that runs on this computer comes from this computer: its own address is `127.0.0.1`
  then, and its `stream.start` can reach the programs that listen here.
- A token whose level the service does not know lets nobody in (`rights` is absent in `access.list`).

**Not over the network** (`not_permitted`; `session.hello` does not list them): `service.shutdown`, `access.*`, `images.import`,
`layers.add`, `layers.check`, `layers.build`, `layers.build_cancel`, `devices.diagnose`, `device.endpoint`; in `device.call` the LVMP methods `display.screenshot`, `display.frames`, `display.stream.*`,
`display.window.*`, `audio.listen`, `app.install`, `file.put`, `transfer.cancel`, `agent.trace` and those that change snapshots (`snapshots.*` of the service do it). The screen comes as a WHIP
stream, with its sound when asked for (`stream.start`, [`stream.md`](stream.md)).

## Prepared images (1.9)

The first boot of a device does work that every device of the same image repeats. `images.prepare` does it once
([ADR 0029](adr/0029-prepared-images.md)): the service boots a hidden device of the image (`boot`), waits until Android
is idle (`settle`), lets it power off (`stop`) and keeps its disk (`keep`). `devices.create` copies that disk from then
on. The hidden device has no network and is in no list, count or event of devices.

`ImageInfo.prepared` `{prepared_at_ms, size_bytes}` is there while a prepared disk of the installed version is kept.
It serves a device with the same `userdata` size and without layers, boot properties or a kernel of its own; any other
device starts from the plain image without an error, and so does one whose copy failed. `DeviceInfo.prepared` tells which
way was taken. A new version of the image needs a new preparation.

A preparation belongs to the connection that asked for it, as a pull does: it ends when that connection ends. While one
runs, `images.delete` and `images.pull` of the image fail with `busy`, and so does `service.shutdown` without
`stop_devices`.

Every device resets Android's per-app IDs and gets its own serial number, Wi-Fi name, SIM, battery and sensors, as a clone
does. Other values Android generates once at its first boot may be the same on devices made from one prepared disk; a
client that needs devices with nothing in common creates them with `prepared: false`.

An image without the Luzarix agent cannot give copies an identity of their own: `not_supported`, detail `no_agent`.

## Own system images (1.9)

`images.import` with `base` takes a system image alone, such as a Generic System Image (GSI), and puts it over the board of an
installed image ([ADR 0047](adr/0047-own-system-image.md)): `{"path": "C:/images/system.img.gz", "base": "android-17-x86_64-luz"}`.

- `path`: a raw or sparse `system.img`, alone, packed with `gz`, or in a `zip` under that name. `xz`, `7z` and `zstd` are refused with
  the advice to unpack them first. Without `base` such a file is refused with `invalid_params` and the detail `base`, before anything is
  written: a client then asks for the base and calls again.
- `base`: an installed image that was not made this way itself. Its files are shared with the result, so it may not be deleted
  before the images made of it.
- Before anything is written, the file is checked against the base: x86_64, not an older Android, the vendor interface, the room in the
  partition table and on the disk. A packed file is unpacked first (stage `unpack` of `image.import_progress`), then come `check`, `copy`,
  `index` and `boot`.
- The result has a new id, `android-<version>-x86_64-system` unless `id` names one, and `made_of`
  `{base, base_version, system, build, notes}`: `system` is the name of the file, `notes` are sentences for people about what
  is missing or may not work.

`features` of the result are what is really in it. An image with its own `product` has no Luzarix agent, so the feature `agent` and those
that need our `product` (`layers`, `layer_setup`, `root_switch`, `camera_source`, `video_decoding`) are missing. On its devices every call that needs the agent
(clipboard, files, the UI tree, text beyond the letters of a US keyboard, `agent.*`) answers `not_supported` at once, with the detail `no_agent`; touch, keys, the screen, sound, sensors and ADB
work. `devices.clone` and `images.prepare` answer the same, because the copies would share one Android ID.

## Snapshots (1.9)

A device can go on where it was ([ADR 0040](adr/0040-saved-states.md); files: [`snapshot.md`](snapshot.md)).

- **`devices.suspend`** instead of `devices.stop`: the apps stay open. The device is `stopped` with `suspended: true`, takes no
  processor time and no memory, and its next start goes on in seconds. `devices.start` with `cold: true` boots it instead.
- **`snapshots.*`** keep a device under a name and bring it back as often as wanted, for example to the moment after a login. Of a
  running device the snapshot holds the running Android; of one that is off, its disk, and the start after a load is a boot.
- A running Android can be saved when the device draws in the mode `guest-cpu` (`graphics.mode`) and the runtime pack has the feature
  `snapshots`; otherwise both calls answer `not_supported` with the reason and the device runs on. A device that is off can be
  saved in every mode.
- While a running device is saved it stands still, for as long as its memory and, for a snapshot, its disk take to write. Its open
  connections end then: an `adb shell` or a file transfer in progress breaks off, and a program connects to ADB again.
- The next start needs the same computer, Windows build, runtime pack, settings and layers. When something differs, or the state is
  damaged, the device **boots** and `restored.refused` says why; what Android had not written to its disk yet is lost then.
- `resource`: not enough room on the disk, checked before anything is written. `busy`: another call works on the files of this device.
- A snapshot holds everything that was in the device's memory and on its disk. Two devices are never made from one snapshot:
  `devices.clone` copies a device that is off, `images.prepare` makes new ones start quickly.

## Layers (1.1)

A **layer** is a read-only image of system apps and files the service builds from a user's package (for example a
package of Google's apps, which Luzarix never ships, ADR 0009) and puts under a device's `product` and `system_ext`
partitions at boot. A device lists its layers in `luz-config` `layers`; the image and its signature stay as they are.
Since 1.9 the package can be a **recipe**: a folder with `recipe.json` and the files it names ([`recipe.md`](recipe.md)).

| Member | What |
|---|---|
| `id`, `name` | Id that `luz-config` names; shown name |
| `kind` | `google_services` (carries `com.google.android.gms`) or `files`; with `google_services` clients show its limits: not Play Protect certified, apps that need Play Integrity do not run, signing in may need the device's registration (`agent.google.id`, LVMP 1.5) |
| `arch`, `api_level` | What the package is for; a device uses the layer only with a matching image |
| `partitions`, `packages` | Partitions it adds to; apps it carries |
| `added_permissions` | Privileged permissions the service added to the package's own allowlist |
| `source`, `size_bytes`, `devices`, `added_at_ms` | Package name and SHA-256; size; devices that use it; when it was added |
| `recipe` (1.9) | For a layer from a recipe: `removed`, the folders of the image's apps its devices do not have, and `setup`, what they apply themselves (`properties`, `settings`, `scripts`, `apps`). With a `setup`, `devices.create` and `devices.update` answer `not_supported` with the detail `config.layers` when the image lacks the feature `layer_setup` |

## Device control

`device.call` is the whole LVMP surface of a running device: input, sensors, GNSS, modem, battery, network,
screenshots, the agent. Its params and result are checked against `lvmp.schema.json` by the device's runtime.
**Frames never pass through the service**: `device.call` with `display.frames` names the device's shared-memory
frame rings and the client maps them itself ([`frames.md`](frames.md), ADR 0006). A client that sends many calls
per second may take `device.endpoint` and speak LVMP to the device directly.

## Tests

| Test | Checks |
|---|---|
| `vmm/crates/api/luz-api/tests/schema.rs` | The checked-in schema matches the types; wire names unique, dotted snake_case, in the documented groups |
| `vmm/crates/api/luz-api/tests/examples.rs` | Every example message decodes and round-trips; every result decodes into its method's type; every request answered once |
| `vmm/crates/service/luz-server/tests/proxies/` | The list of proxies: what it keeps and never shows, every way a device could go around its proxy, changes while it runs, checks and rotation |
| `vmm/crates/service/luz-server/tests/diagnose.rs` | The bundle of a stopped and of a running device: what is in it, what is hidden |
| `vmm/crates/service/luz-server/tests/network/` | Network access over loopback: who gets in, what is refused, limits, TLS; what each level and a token for some devices do and see |
| `vmm/crates/service/luz-server/src/remote/tests.rs` | Every method and event of the contract, and every LVMP method and event, is decided for network clients |
| `tests/contracts/test_api_examples.py` | Independently of the Rust types: every message, params, result and payload against `api.schema.json`; `device.call` params and results against `lvmp.schema.json` |
