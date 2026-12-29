# Device configuration `luz-config`

What the user may change about one device (level "device configuration"). The same file is edited by
the UI ("Advanced", stage B2), by `luzctl device config` and by scripts.

- Schema: [`config.schema.json`](config.schema.json) — **generated** from `vmm/crates/board/luz-config/src/config.rs`;
  regenerate with `LUZ_WRITE_SCHEMAS=1 cargo test -p luz-config --test schema`.
- Examples: [`examples/config-minimal.json`](examples/config-minimal.json) (only the required members),
  [`examples/config-testing-custom.json`](examples/config-testing-custom.json) (most members overridden),
  [`examples/config-phone-mobile.json`](examples/config-phone-mobile.json) (1.1: mobile network, wallpaper, screen
  kept on).
- The service API carries this document as a device's `config` ([`api.md`](api.md)).
- Format: JSON now; YAML with the same schema from stage B2.

## Resolution

```
profile defaults  ←  members of the configuration  →  board description (lvb/1)  →  luzvm
```

Every member is optional except `luz_config`, `profile` and `image`; an absent member takes the profile default
(`vmm/crates/board/luz-config/src/profile.rs`, table in [`board.md`](board.md), "Profiles"). The resolved board
must validate against `lvb.schema.json` and the rules outside it; otherwise the device does not start and the
report names the member that broke the rule.

`profiles.list` of the service returns these numbers. Before lea/1 1.9 the service gave every profile the same 2 vCPU,
2048 MiB, 720×1280 at 320 dpi and 6 GiB of `userdata` for members left out; devices made then keep these values, which
the service writes into their configurations once. `userdata` takes what Android keeps in it, not its size.

| Member | What | Notes |
|---|---|---|
| `profile` | `minimal`, `automation`, `testing`, `performance` | Sets the defaults and the limits (`minimal`: at most 2 vCPU, no sound) |
| `image` | `id`, optional `version` of an image pack ([`packs.md`](packs.md)) | No version: the newest installed one |
| `cpu` | `count`, `hidden_features` | Required `lvb/1` features (`avx2`, `xsave`) cannot be hidden |
| `memory` | `size_mib` | Multiple of 256 |
| `display` | `width`, `height`, `dpi`, `refresh_hz`; 1.1: `keep_on` | Even sizes; 30 / 60 / 90 / 120 Hz: 30 is a 60 Hz display on which Android renders at most 30 frames a second, and a large display cannot have the highest rates ([ADR 0042](adr/0042-gamepad-and-refresh-rate.md)); `keep_on`: no screen timeout, no lock screen, the power key does nothing (ADR 0007, 0008) |
| `gpu` | `mode` (1.3): `auto`, `gpu`, `host-cpu`, `guest-cpu` | Absent: `auto` — the host GPU when it can render the guest, otherwise `guest-cpu`; a device that cannot start on the GPU starts on `guest-cpu` with a notice. `gpu`: gfxstream + ANGLE on the host's Vulkan driver; `host-cpu`: the same on SwiftShader of the host; `guest-cpu`: SwiftShader in the guest. Before 1.3: `2d` (= `guest-cpu`) and `gfxstream` (= `gpu`), still read |
| `devices` | `wifi`, `ethernet`, `balloon`, `sound`, `gamepad`, `pvpanic`, `uart`, `video_decoding` | Optional devices of `lvb/1` only; mandatory ones cannot be switched off. `balloon`: memory Android frees goes back to the host, on in every profile; needs a runtime pack with `memory_return` ([ADR 0034](adr/0034-memory-returned-to-the-host.md)), without it the device keeps its memory. `sound`: off — Android's sound goes nowhere and its apps record silence; needs a runtime pack with `host_sound` ([ADR 0036](adr/0036-sound.md)), an older one plays always. `gamepad`: on in the profile `performance`; needs a runtime pack with `input_from_file` (ADR 0042), without it the device has none. `video_decoding`: off; on — this computer's graphics card decodes the videos of apps, where it can. It takes more of the processor than Android's own decoders do ([ADR 0041](adr/0041-video-decoding.md)) |
| `kernel` | `extra_cmdline` | Appended to the board command line |
| `boot_properties` | `androidboot.*` only | Passed through bootconfig |
| `disks` | `userdata_size_mib` | |
| `power_mode` | `performance`, `balanced`, `eco` | The lowest mode the render rate drops to while nobody watches the device: 60 / 30 / 20 Hz on a 60 Hz display (ADR 0022). The host's processor too: an idle device gives way to other programs with `balanced`, and also runs at a low clock with `eco` ([ADR 0030](adr/0030-idle-power-and-root-switch.md)). While other programs take the whole processor, such a device may stand still for several seconds at a time. Automation that runs without a window and must not be held up wants `performance` |
| `root` (1.4) | `true`, `false` | Absent: `true` — `adb root` and `su` work, as on every `userdebug` build. `false`: they give nothing, from the next start on; a safety switch that hides nothing. Needs an image with the feature `root_switch` ([`packs.md`](packs.md)); others are refused with `not_supported` ([ADR 0030](adr/0030-idle-power-and-root-switch.md)) |
| `recovery` (1.4) | `after_failure?`, `when_frozen?` | `after_failure`, absent: on — a booted device whose virtual machine ended by a failure is started again. `when_frozen`, absent: off — a device that answers nothing for 60 s is ended and started again; for scenarios that run alone, a wrong guess costs a person's work ([ADR 0046](adr/0046-restart-after-failure-and-host-limits.md)) |
| `network` (1.1) | `mode`: `wifi`, `mobile` (`country`, `operator?`, `generation?`, `number?`), `none`; `proxy?` or `proxy_id?` (1.4) with `wifi` and `mobile` | Absent: Wi-Fi. Mobile: an operator of the catalog (SIM, APN, signal); no operator: a random nationwide one; the number is kept by the device. `proxy`: `http://`, `socks4://` or `socks5://` URL (`user:password@` allowed) for all of the device's traffic — TCP, UDP (`socks5` only) and DNS, nothing around it; needs the runtime's own network stack (`luz-net`, ADR 0024), else `not_supported`. `proxy_id`: a proxy of the service's list by its id instead (`lea/1` `proxies.*`, [ADR 0049](adr/0049-list-of-proxies.md)); the device starts with the address the list has then, and not at all when the proxy is not there |
| `wallpaper` (1.1) | A wallpaper variant the image offers | Absent: one of the calm ones by chance (`calm` of the image's `wallpapers.json`), chosen at creation and kept |
| `apps` (1.4) | Names of optional apps of the image, at most 16 | Absent: none. Apps that are in the image and that a device has only when its owner picks them: `clock`, `calendar`, `calculator`, `notes`, `music`, `recorder` in ours. Applied at the next start; what a user removes on the device stays removed. A name the image does not have (feature `app_<name>`, [`packs.md`](packs.md)) is refused with `not_supported` ([ADR 0051](adr/0051-own-look-and-closed-adb.md)) |
| `time_zone` (1.4) | An IANA name (`Europe/Berlin`) | Absent: that of the place the device goes online from — with a proxy of the list the one its last check found, with a mobile network that of the operator's country, else this computer's. Behind a proxy nobody checked, Android keeps the one it has, GMT at first. Taken at each start; a time zone set on the device stays until this one changes. An unknown name is `invalid_params` ([ADR 0053](adr/0053-time-zone-and-place.md)) |
| `layers` (1.2) | Ids of the user's layers, lowest first, at most 8 | `lea/1` `layers.*` ([ADR 0012](adr/0012-layers.md)); each must match the image's architecture and API level |

The configuration describes a device of its class; it has no members for impersonating a real model, an IMEI or
a subscriber.

## Versioning

`luz_config: "1.<minor>"`, currently **1.4** (ADR 0011: `network`, `wallpaper`, `display.keep_on`; ADR 0012:
`layers`; 1.3: the `gpu.mode` values of accelerated graphics, ADR 0017 / stage A9; 1.4: `root`, ADR 0030, `recovery`, ADR 0046, `network.proxy_id`, ADR 0049, `apps`, ADR 0051, and `time_zone`, ADR 0053). A minor version
adds optional members; a reader of 1.N reads every 1.M file with M ≤ N
and rejects unknown members of newer minors with a clear message. A major version (`2.0`) comes with a converter
in `luzctl` and an ADR.
