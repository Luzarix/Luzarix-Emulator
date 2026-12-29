# luzctl

The command line of the Luzarix Emulator: every call of the service API `lea/1` ([`docs/api.md`](../docs/api.md)) from
scripts. The binary is built from `vmm/bins/luzctl`; this folder holds the command reference.

`luzctl` talks to `luzd`, the per-user service that owns devices and images, and starts it when it does not run
(`luzd` next to `luzctl`, or `LUZD_EXE`). `LUZD_ENDPOINT` points it at another service and never starts one.

## Commands

```
luzctl [--json] service status
luzctl [--json] service stop [--stop-devices]

luzctl [--json] host check [--refresh]

luzctl [--json] catalog [--refresh]
luzctl [--json] runtime list
luzctl [--json] runtime pull [--version V]
luzctl [--json] pull cancel <id>@<version>

luzctl [--json] images list
luzctl [--json] images pull <image> [--version V]
luzctl [--json] images import <path> [--base IMAGE] [--id ID] [--no-boot-check]
luzctl [--json] images prepare <image> [--again | --cancel | --delete]
luzctl [--json] images rm <image>[@version]

luzctl [--json] image recipe init <folder>
luzctl [--json] image recipe check <folder> [--image ID]
luzctl [--json] image recipe build <folder> [--image ID] [--name NAME]

luzctl [--json] layers list
luzctl [--json] layers add <package archive or folder> [--name NAME]
luzctl [--json] layers rm <layer>
luzctl [--json] layers refresh <layer> --from <device> [--name NAME]

luzctl [--json] devices list
luzctl [--json] devices create <name> --image ID [--cpus N] [--memory MiB] [--size WxH] [--dpi N]
                [--network wifi|none|mobile:CC[:MCCMNC[:2g|3g|4g|5g]]] [--proxy URL|PROXY] [--wallpaper NAME] [--keep-on]
                [--graphics auto|gpu|host-cpu|guest-cpu] [--power performance|balanced|eco] [--recovery off|failure|frozen] [--app NAME]... [--no-root]
                [--layer ID]... [--label key=value]... [--config FILE] [--plain-image]
luzctl [--json] devices edit <device> [--name NAME] [--label key=value]... [--config FILE] [--proxy URL|PROXY|none] [--force]
luzctl [--json] devices rm <device> [--force]
luzctl [--json] devices clone <device> <name>
luzctl [--json] devices start <device> [--wait] [--cold]
luzctl [--json] devices stop <device> [--force] [--timeout-ms N]
luzctl [--json] devices suspend <device> [--force]
luzctl [--json] devices kill <device> [--force]

luzctl [--json] snapshot list <device>
luzctl [--json] snapshot save <device> <name> [--force]
luzctl [--json] snapshot load <device> <name> [--force]
luzctl [--json] snapshot delete <device> <name> [--force]

luzctl [--json] device <device> info
luzctl [--json] device <device> health
luzctl [--json] device <device> tap <x> <y>
luzctl [--json] device <device> swipe <x1> <y1> <x2> <y2>
luzctl [--json] device <device> text <text>
luzctl [--json] device <device> key <KEY_NAME>
luzctl [--json] device <device> screenshot <file.png>
luzctl [--json] device <device> install <apk>...
luzctl [--json] device <device> put <file>...
luzctl [--json] device <device> diagnose [--out <folder>] [--trace <seconds>] [--memory]
luzctl [--json] device <device> call <lvmp method> [<json params>]

luzctl [--json] streams list
luzctl [--json] streams start <device> <whip url> [--token TOKEN | --token-env NAME] [--fps N] [--bitrate-kbps N] [--codec h264|auto|hevc|av1] [--sound]
luzctl [--json] streams stop <stream>

luzctl [--json] network operators [--country CC]
luzctl [--json] profiles list

luzctl [--json] proxies [list]
luzctl [--json] proxies add <url>|- [--name NAME] [--rotate-url LINK]
luzctl [--json] proxies import <file>|- [--kind http|socks4|socks5]
luzctl [--json] proxies update <proxy> [--url URL|-] [--name NAME] [--rotate-url LINK]
luzctl [--json] proxies delete <proxy> [--detach]
luzctl [--json] proxies check <proxy>|<url>|--all
luzctl [--json] proxies rotate <proxy>

luzctl [--json] access on <address:port> [--page https://PAGE]... [--host NAME]... [--stream-host HOST]... [--tls] [--certificate FILE --key FILE]
luzctl [--json] access off
luzctl [--json] access list
luzctl [--json] access add <name> [--rights view|control|manage] [--device DEVICE]...
luzctl [--json] access remove <name>

luzctl <group> --help
luzctl --version | help
```

- `<device>` is a device's id or its name (ignoring case). Names with spaces need quotes.
- `devices create` builds a `luz-config` 1.1 document ([`docs/config.md`](../docs/config.md)) from the options, on top of
  `--config FILE` when given; `--keep-on` keeps the screen on and the lock screen off (a device on a desk).
- `--power` is the lowest power mode a device nobody uses drops to: with `eco` it takes the least of the computer, with
  `performance` it never slows down. `--no-root` switches `adb root` and `su` off in the device, a safety switch; images older
  than it are refused ([ADR 0030](../docs/adr/0030-idle-power-and-root-switch.md)). `profiles list` shows the profiles.
- `--app` gives the device an optional app of the image (`clock`, `notes` …; the option may repeat): without it they stay off
  ([ADR 0051](../docs/adr/0051-own-look-and-closed-adb.md)).
- `--graphics` says what draws the device's screen: a graphics card of this computer (`gpu`), its processor (`host-cpu`) or Android
  itself (`guest-cpu`); without it the service chooses. `--recovery` says when the service starts the device again by itself: `off`,
  after a failure (`failure`, also without the option), or also when it stops answering (`frozen`).
- `devices start --wait` returns once the device runs, or fails when it stops while booting.
- `stop`, `kill`, `suspend`, `edit`, `rm` and the snapshot commands that change something need `--force` for a device another
  program created.
- `devices suspend` saves the running Android and ends the device; `devices start` goes on from there in seconds, `devices start
  --cold` boots instead. `snapshot save` keeps a device under a name, running or off, and `snapshot load` brings it back as often as
  wanted ([ADR 0040](../docs/adr/0040-saved-states.md)). A running device can be saved with the graphics `guest-cpu`, one that is
  off with any. Saving a running device ends its ADB connections: `adb` connects again, a command in progress breaks off.
- `layers refresh` builds a new layer from a layer and the newer versions of its apps that updated themselves on a
  running device that uses it ([ADR 0016](../docs/adr/0016-layer-refresh.md)); the old layer stays.
- `device … health` lists trouble inside Android since the device started (ANR, crashes, restarts, low memory) and
  its memory (LVMP `vm.health`, [ADR 0014](../docs/adr/0014-device-health.md)); `device … info` sums it up.
- `host check` tells whether this computer is ready: the hypervisor probes and the graphics tier — which GPU renders
  `auto` devices, its driver, and whether gfxstream started on it (kept until `--refresh`; ADR 0018). `device … info`
  shows how a device draws and why the GPU was not used when it was not.
- `service status` also lists what is missing for devices to start (`missing`), for example a runtime pack. It never starts
  the service: exit code 3 when it does not run. `service stop` has nothing to do then and succeeds.
- `catalog` lists the runtime packs and images of the newest release, `runtime pull` and `images pull` download, verify
  and install them ([ADR 0028](../docs/adr/0028-downloads-from-releases.md)): on a new computer `runtime pull`, then
  `images pull <image>`. The progress goes to stderr, the result to stdout. **Ctrl-C stops a pull**, as `pull cancel`
  does from another terminal; the next pull of the same item goes on where it stopped. Devices start with the newest
  installed runtime pack unless the settings name another one (`runtime list` says which); running devices keep theirs.
- `images import` takes an Android build made for the board, or, with `--base`, a system image alone (GSI: `system.img`, also in `gz`
  or `zip`) that gets the kernel and the vendor part of the installed image `IMAGE` ([ADR 0047](../docs/adr/0047-own-system-image.md)).
- `images prepare` does the work of an image's first start once and keeps the result
  ([ADR 0029](../docs/adr/0029-prepared-images.md)): `devices create` copies it from then on, unless `--plain-image` or a
  setting it does not fit (a layer, for example). It takes minutes; the progress goes to stderr, and **Ctrl-C ends it**, as
  `--cancel` does from another terminal. `--again` makes it anew, `--delete` frees its room; `images list` shows its size.
- `image recipe` makes an image of your own without compiling ([`docs/recipe.md`](../docs/recipe.md)): `init` writes an example
  into a folder and needs no service, `check` names every problem with its line and exits with 2 when there is one, `build`
  makes a layer for `devices create --layer`. The progress goes to stderr, and **Ctrl-C ends a build** without leaving anything.
- `proxies` keeps the list of proxies that devices use ([ADR 0049](../docs/adr/0049-list-of-proxies.md), [`docs/api.md`](../docs/api.md),
  "Proxies"). `<proxy>` is its id, its name (ignoring case) or its `host:port`. `import` reads one proxy per line, as
  `kind://[user:password@]host:port`, `host:port`, `host:port:user:password` or `user:password@host:port`; `--kind` is the kind of the
  lines that name none (`http` without it), and every line that gave no proxy is named with its reason. An empty `--name ""` or
  `--rotate-url ""` takes the member away. `delete --detach` also deletes a proxy that stopped devices use: they connect directly from then on.
  **Passwords**: with `-` in the place of an address or a file it is read from stdin, where no other program can see it; none is ever printed.
- `proxies check` tells whether a device would reach the internet through a proxy, how fast, and with which address and country;
  the exit code is 1 when it would not (with `--all`: when one of them does not work). `rotate` opens the provider's link for
  another exit address and checks the proxy then.
- `--proxy` of `devices create` and `devices edit` takes a proxy of the list or a whole address, which only this device has then;
  `none` lets the device connect directly. The proxy of a running device changes at once, everything else of `edit --config` needs it stopped.
- `access` is about programs on other computers and web pages ([`docs/api.md`](../docs/api.md), "Network access"): `add` makes a
  token and prints it once, `list` shows where the service listens, the certificate's SHA-256 that clients compare, and who
  has a token and for what, `remove` takes one back and ends its connections. The network itself is switched on in `settings.json` or
  with `luzd --listen <address:port>`. No command takes a token as an argument, where other programs could read it.
  `--rights` says what the token allows: `view` sees the devices and their screens, `control` also works in them, starts and
  stops them, `manage` does everything ("What a token allows" there). Without it the command asks, in a terminal; a script
  has to say it. With `--device` (repeatable; `view` and `control`) no other device exists for the token's clients.
  `--stream-host` names a computer that tokens below `manage` may send a screen to.
- `network operators` lists the operators for `--network mobile:CC:CODE:GENERATION`.
- `device … install` installs apps on a running device and `device … put` copies files into its Download folder
  ([ADR 0032](../docs/adr/0032-install-and-copy-files.md)). `install` takes APKs only; a `split_*.apk` goes with the
  `base.apk` of its own folder as one installation, every other APK is an app of its own. Each app or file prints one
  line when it is done (with `--json` its result, one document each); the first refusal ends the command. The progress
  is one line on stderr in a terminal. **Ctrl-C cancels the transfer** and waits for the device's answer (exit code 7;
  an app Android is already installing is still installed); a second Ctrl-C leaves at once.
- `device … diagnose` makes one file of everything an analysis of a problem needs ([`docs/diagnostics.md`](../docs/diagnostics.md)) and
  prints what is in it and what was left out: look at it before you send it to anybody. It works with a stopped device too.
  `--trace 10` records ten seconds of a running device first, `--memory` adds the memory of a crashed process, `--out` copies
  the file into a folder.
- `device … call` sends any LVMP method ([`docs/lvmp.md`](../docs/lvmp.md)) and prints its result as JSON.
- `device … screenshot` reads the newest frame from the device's frame ring on this machine
  ([`docs/frames.md`](../docs/frames.md)) and writes a PNG.

- `streams start` sends the running device's screen to a WHIP server ([`docs/stream.md`](../docs/stream.md)). A stream
  belongs to the connection that started it, so the command stays connected, prints each state (`connecting`, `live`
  with the source and the encoder, `ended`) and returns when the stream ends; **Ctrl-C ends the stream**. Exit code 0
  when it was stopped (Ctrl-C of another terminal, `streams stop`), 7 when the device stopped, 1 when the server or the
  encoder failed. `--codec` names the codec of the picture; without it H.264, which every player shows. With
  `auto` the server chooses among those this computer encodes in hardware (`host check` lists them), and H.264.
  `--sound` sends what the device plays too; when the server refuses the sound, the picture goes on and the command says why. `--token-env NAME` reads the server's bearer token from an environment variable, which keeps it out
  of process lists. With `--json` every state is printed as a `StreamInfo` document, the last one is `ended`.
- `streams list` shows every stream of the service with the frames sent so far; `streams stop` ends one.

## Output

Text by default: a table for lists, `key  value` lines for one device. `--json` prints the API's own result
(`docs/api.schema.json`), unchanged — use it in scripts that need every member.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Done |
| 1 | Another error of the service (its message is printed); `proxies check`, `rotate`: the proxy does not work |
| 2 | Wrong command line, or params the service refused |
| 3 | The service cannot be reached or started |
| 4 | No such device, image or proxy (`not_found`) |
| 5 | The name is taken, the image or the proxy is in use, or a file is there already (`conflict`) |
| 6 | Another program's device: repeat with `--force` (`force_required`) |
| 7 | The device's state does not allow it, e.g. not running (`vm_state`) |
| 8 | Not available on this host, runtime or version (`not_supported`, `method_not_found`, `incompatible`) |
| 9 | Timed out or busy: may succeed when repeated (`timeout`, `busy`) |
| 10 | A download failed: the network, the source, a digest or a signature (`download`; the address is printed) |

## Example

```
luzctl runtime pull
luzctl images pull android-17-x86_64-luz
luzctl devices create Pixel --image android-17-x86_64-luz --keep-on
luzctl devices start Pixel --wait
luzctl device Pixel key KEY_HOMEPAGE
luzctl device Pixel screenshot pixel.png
luzctl --json device Pixel call battery.status
luzctl devices stop Pixel
luzctl devices rm Pixel
```
