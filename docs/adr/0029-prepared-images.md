# 0029 — Prepared images: the first boot is done once per image (lea/1 1.9)

- Status: accepted (task S1); checked on devices 2026-12-23 (image `luz28`, `tests/spikes/release/image_check.py`): the
  preparation took 118–120 s and 2.6 GB, a device made from it started in 19–22 s, one of its own in 39 s, on a computer
  that did other work meanwhile
- Date: 2026-12-23

## Context

The first boot of a device formats `userdata`, lets system apps set themselves up and optimises them (dexopt). Every
device of the same image repeats this work, and Android stays busy with it for a while after the boot. `devices.clone`
already copies a stopped device's disk and gives the copy an identity of its own (`luz-device`, `clone`), but it needs
a device the user made and used.

## Decision

- **A prepared disk.** On request the service starts a hidden device of the image, waits until Android is idle, lets it
  power off and keeps its disk. `devices.create` then copies that disk (sparse) instead of starting from the plain
  image. It is a clone in substance and uses the same code: the copy gets the `identity-reset` marker, and the serial
  number, Wi-Fi name, SIM, battery and sensor files are generated for each device as before.
- **Nothing of a user gets into it.** The hidden device has `network.mode` `none`, no account and no layer. It has a
  supervisor of its own that reports to nobody, so it is in no list, count or event of devices.
- **Only on request, never required.** Without a prepared disk, or when it does not fit, a device starts from the plain
  image as before; `DeviceInfo.prepared` tells which way was taken. It fits when the image's version and installation
  are the same, the `userdata` size is the same, and the device has no layers, boot properties or kernel of its own: these
  change what the first boot does. `prepared: false` of `devices.create` asks for the plain image.
- **Kept in the service's data folder**, `<data>/prepared/<image id>/` (`os_disk.img`, `prepared.json`): image folders
  are read-only and may be the user's own. Work happens in folders next to it whose names start with a dot; the finished
  folder is renamed into place. The disk goes with its image and with a new version of it. What a crashed service left
  is ended and removed at the next start, over the device's own LVMP endpoint: a process id kept on the disk may belong
  to another program by then.
- **Android is idle when its log falls silent**: less than 60,000 bytes of the device's log within 30 s, not before 60 s
  after the boot, and after 10 minutes in any case. The service has the log of every runtime already, so neither LVMP nor
  the agent changes. A device that does not power off by itself within 90 s gives no disk: its file system may be cut off
  in the middle of its work.
- **lea/1 1.9** (optional additions, hidden from older sessions):
  - `images.prepare {image, again?}` → `ImageInfo` once the disk is kept. A prepared image is returned as it is unless
    `again`. One at a time per image (`busy`); it ends with the connection that asked for it, as a pull does.
  - `images.prepare_cancel {image}` → `{}`; `images.prepared_delete {image}` → `{}`.
  - Events `image.prepare_progress {image, version, stage, percent}` (stages `boot`, `settle`, `stop`, `keep`) and
    `image.updated` (`ImageInfo`), when a preparation ended either way or the disk was deleted.
  - `ImageInfo.prepared` `{prepared_at_ms, size_bytes}`, `DeviceInfo.prepared`, `devices.create` `prepared`.
- `luzctl images prepare <image> [--again | --cancel | --delete]`, `luzctl devices create … --plain-image`, and the size of
  the prepared disk in `luzctl images list`.

## Consequences

- **What the identity reset leaves out is shared.** It gives a copy its own Android IDs: init removes the per-app ones
  (`settings_ssaid.xml`) before Android reads them, and the host sets another device-wide `android_id` through the agent
  at the first boot. Everything else that Android generates once is the same on every device made from one prepared disk,
  as it is on clones: by Android's sources at least the Keystore key behind randomised Wi-Fi addresses (the address also
  depends on the network's name, which is each device's own). Two such devices have to be compared, and the reset
  extended where needed, before clients offer prepared images by default.
- The gain is not known yet. Dexopt alone is a small part of it (below); the rest is the formatting and the work of the
  system apps after the boot.
- A prepared disk takes room for as long as it is kept, and every device made from it starts with a disk of that size.
- A `luzd` older than 1.9 rejects the member `prepared` of a device's record and does not list such a device.
- If live runs show that the log is a poor sign of idleness, an agent command for the processor load can replace the rule
  without a change of the contract.

## Evidence

- Logs kept from development devices, 4–19 December 2026, read for this record: 95 of 96 first boots fell silent by the
  rule above, a median of 76 s after the boot (90 % within 108 s, 213 s at most). The rule was chosen from these same
  logs, so they do not confirm it for other images or computers.
- Dexopt in 116 first boots of the same logs ran before the boot completed and took a median of 7 s, 90 % within 16 s,
  37 s at most.
- Tests with the runtime without VMs: `luz-library` (`prepared.rs`, `space.rs`), `luz-runner` (`settling.rs`),
  `luz-server/tests/prepare/` (two clients, cancelling, a client that goes, an image that fails to start or does not
  power off, an image deleted meanwhile, leftovers of a crash), `luzctl/tests/prepare.rs`. The 10-minute limits have no
  service test. No VM was started for this record.
