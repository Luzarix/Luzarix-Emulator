# Virtual board `lvb/1`

Contract of the virtual hardware that `luzvm` assembles and that Android images rely on.
A board description is a JSON document validated by [`lvb.schema.json`](lvb.schema.json); examples:
[`examples/lvb-x86_64-minimal.json`](examples/lvb-x86_64-minimal.json),
[`examples/lvb-arm64-automation.json`](examples/lvb-arm64-automation.json).

The board description is the **resolved** machine: `luz-config` (the user-editable device configuration,
[`config.md`](config.md)) plus a profile resolve into one board description, and `luzvm` assembles exactly that.

## Versioning

| Field | Meaning | Changes when |
|---|---|---|
| `lvb` | Contract version `"1.<minor>"` | Minor: additive change (a new optional device type or field). Major (`lvb/2`, new schema file): anything an existing image or board could break on. Both need an ADR |
| `revision` | Revision of this board description's data | Any change of values (channel table, defaults) that stays inside the contract |

An image manifest names the contract versions it supports ([`packs.md`](packs.md)); `luzvm` refuses a board whose
major version it does not implement, and an image whose supported range does not contain the board's version.

## Machine

| Element | x86_64 (Windows, WHP) | arm64 (macOS, HVF) |
|---|---|---|
| vCPU | 1–8; required features `avx2`, `xsave` | 1–8, not more than the host performance cores |
| Interrupts | `x2apic` in the hypervisor, MSI-X | `gicv3` (`hv_gic` on macOS 15+), MSI |
| Clock | `hyperv-reference-tsc`, `hyperv-stimer` | `arm-generic-timer` |
| Power and reset | ACPI | PSCI |
| Boot | `direct`: kernel + initramfs + bootconfig (`androidboot.*`) | the same |
| Hardware description | ACPI tables | flattened device tree |
| Device transport | PCI | PCI |

The guest CPU is never emulated: the vCPU features are the host features minus an optional
mask from the device configuration.

## Disks

**lvb 1.1** (ADR 0002): Android finds its partitions by GPT name (`/dev/block/by-name/<name>`), so disk roles are
GPT partitions. Entries with the same `gpt_disk` form one GPT disk in list order; the partition name is the role, plus
`_a` when `slotted`. `androidboot.boot_devices` is the PCI path of the first GPT disk. A `shared` partition (super)
is the same read-only file for every device of one image, referenced by the composite disk (`luz-disk`).
Boards of lvb 1.0 (one disk per role) stay valid but boot no Cuttlefish image.

| Role | Access | Notes |
|---|---|---|
| `super` | read only, `shared: true` | One copy for all devices of the same image; dynamic partitions (`system`, `vendor`, `product`, …) |
| `userdata` | read-write | Per device |
| `misc` | read-write | Bootloader messages |
| `metadata` | read-write | Metadata encryption, OTA state |
| `vbmeta`, `vbmeta_system`, `vbmeta_vendor_dlkm`, `vbmeta_system_dlkm` | read only, slotted | Needed: first-stage fstab verifies with `avb=` (A1) |
| `boot`, `init_boot`, `vendor_boot` | read only, slotted | Not read with direct boot; kept for recovery and OTA tools (lvb 1.1) |
| `frp` | read-write | lvb 1.1: `PersistentDataBlockService` stops `system_server` without it (A1) |

All four non-optional roles are mandatory. Device: `virtio-blk` (multi-queue, discard) or `virtio-pmem` (DAX, optional).

## Devices

| Type | Presence | Parameters | Notes |
|---|---|---|---|
| `virtio-console` | mandatory, exactly one | `ports` | Ports are the console channels below |
| `virtio-vsock` | mandatory, exactly one | `guest_cid` (3) | Vsock channels below |
| `virtio-rng` | mandatory | — | |
| `virtio-input` | mandatory `multitouch` and `keyboard`; optional `gamepad` | `kind` | |
| `virtio-net` | mandatory `mobile`; optional `wifi`, `ethernet` | `role`, `queues`, `features` | All to the per-device netstack; Wi-Fi through `mac80211_hwsim` in the guest |
| `virtio-gpu` | mandatory | `mode` (`2d`, `gfxstream`), `displays`, `blob`, `host_visible` | `2d` + SwiftShader in the guest in phase A; `gfxstream` in stage B6 |
| `virtio-balloon` | optional | `free_page_reporting`, `stats` | Free memory goes back to the host ([ADR 0034](adr/0034-memory-returned-to-the-host.md)); the last device on the bus |
| `virtio-snd` | optional | `outputs`, `inputs` | One output and one input; the sound goes to the device's runtime ([ADR 0036](adr/0036-sound.md)); never in `minimal` |
| `rtc` | mandatory | `model` (`cmos` on x86_64, `pl030` on arm64) | |
| `vmgenid` | mandatory | — | Changes after snapshot restore and clone |
| `pvpanic` | optional | — | |
| `uart` | optional | `model` (`16550`, `pl011`) | Early boot console only |

## Channels

Cuttlefish guest images hard-code their channels, so the board keeps the Cuttlefish numbering.
Revision 1 (2026-11-29) is verified against `device/google/cuttlefish` `android17-release`,
`host/libs/vm_manager/vm_manager.h` (`kDefaultNumHvcs = 20`), the branch of the pinned build 16968706.
Revision 0 had 18 ports with `sensors` on 13; the next Cuttlefish branch is checked again at every image update.
Revision 3 (2026-11-30) gives the vacant port 13 to `luzarix-agent-key`: the host answers the agent's `KEY?` with
`KEY <64 hex>`, the per-instance key that authenticates the host on vsock 9900 (ADR 0003). Cuttlefish leaves
port 13 unused, so the images are unaffected.

Console ports (`/dev/hvc<index>`), contiguous from 0:

| Index | Name | Index | Name |
|---|---|---|---|
| 0 | `kernel-console` | 10 | `oemlock` |
| 1 | `serial-console` | 11 | `keymint` |
| 2 | `serial-logging` | 12 | `nfc` |
| 3 | `keymaster` | 13 | `luzarix-agent-key` |
| 4 | `gatekeeper` | 14 | `mcu-control` |
| 5 | `bluetooth` | 15 | `mcu-uart` |
| 6 | `gnss` | 16 | `ti50-tpm` |
| 7 | `location` | 17 | `jcardsimulator` |
| 8 | `confirmationui` | 18 | `sensors-control` |
| 9 | `uwb` | 19 | `sensors-data` |

A channel without a host service stays open and silent (the guest HAL sees an idle device, not a missing one).

Vsock ports (guest CID 3):

| Port | Name | Service |
|---|---|---|
| 5555 | `adbd` | ADB (host side: our ADB server port) |
| 9600 | `modem` | Modem simulator (stage A5) |
| 6600 | `tombstones` | Crash reports from the guest |
| 9900 | `luzarix-agent` | `luzarix-agent` |
| 9901 | `luzarix-agent` | Files the host sends, one session for each transfer (ADR 0032) |
| 9902 | `luzarix-agent` | Its third session, on which the host waits for the next change of rotation or clipboard (ADR 0035) |
| 9903 | `camera` | The camera HAL of images with `camera_source`: the pictures of its cameras ([ADR 0038](adr/0038-cameras.md)) |
| 9904 | `video-decoder` | The codec service of images with `video_decoding`: one connection for every decoder an app opens ([`video.md`](video.md), [ADR 0041](adr/0041-video-decoding.md)) |

## Profiles

Profiles set defaults and the optional devices; the device configuration can change anything inside
the contract.

| Profile | vCPU | Memory | Display | GPU | Optional devices |
|---|---|---|---|---|---|
| `minimal` | 2 | 2048 MiB | 720×1280, 30 Hz | `2d` | `virtio-balloon` (no sound, no Wi-Fi) |
| `automation` | 2 | 2048–3072 MiB | 720×1280, 60 Hz | `2d` (later `gfxstream`) | `virtio-balloon`, `wifi` |
| `testing` | 4 | 4096 MiB | 1080×1920, 60 Hz | `2d` (later `gfxstream`) | all |
| `performance` | 4–8 | 4096–8192 MiB | 1080×2400, 120 Hz | `gfxstream` | all, `gamepad` |

Rules enforced by the schema: `minimal` has no `virtio-snd`, at most 2 vCPU and a `2d` GPU.

## Rules outside the schema

Checked by `luz-board` when it assembles the machine (stage A4) and by `tests/contracts/test_lvb_schema.py`
for the examples:

1. Device `id` values are unique.
2. Console indexes are unique and contiguous from 0; their count equals `virtio-console.ports`.
3. Vsock ports and channel names are unique.
4. Disk roles are unique.
5. `virtio-input` kinds and `virtio-net` roles are unique.
6. Display sizes are even numbers; `refresh_hz` is one of 30, 60, 90, 120, and not too high for the size (ADR 0042).
7. lvb 1.1: partitions of one `gpt_disk` share `device` and `queues`; `pci_slot` values are unique. The virtio-gpu of
   Cuttlefish images sits on slot 2 (vendor sepolicy `genfs_contexts`).

## Conformance

The `lvb/1` conformance test (stages A3–A4) boots the image and checks from the guest that every mandatory device is
enumerated with the declared features, every console port and vsock channel answers, and the disks carry the
declared roles. Its report is part of an image's compatibility check ([`packs.md`](packs.md)).
