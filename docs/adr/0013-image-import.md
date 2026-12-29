# 0013 — Image import: accepted layouts and the compatibility check (lea/1 1.1)

- Status: accepted
- Date: 2026-12-03

## Context

`images.import` has been in the contract since lea/1 1.0 (ADR 0011) with its layouts left to "the import work". A
user brings an Android build for the virtio / Cuttlefish board — their own build, an AOSP CI build, or an image our
pipeline made on their machine — and wants it next to ours, with a clear answer whether it boots on `lvb/1`. Its
content is the user's responsibility (ADR 0009).

## Decision

- **Layouts** `images.import` accepts:
  1. a runtime image folder: `kernel`, `vendor_ramdisk`, `generic_ramdisk`, `bootconfig.txt`, `cmdline.txt` and
     `img/` (`super.img`, `vbmeta*.img`, `boot.img`, `init_boot.img`, `vendor_boot.img`, `userdata.img`), with or
     without `pack.json`;
  2. a Cuttlefish target-images archive (`*-img-*.zip`) or its unpacked folder: `boot.img`, `init_boot.img`,
     `vendor_boot.img`, `super.img`, `vbmeta*.img`, `userdata.img`. The service takes the kernel, the generic and
     vendor ramdisks, the command line and the bootconfig out of the boot images (boot image header 3 / 4), as the
     image pipeline does.
  A system image alone (GSI) over our `vendor` is ADR 0047.
- **Steps**, reported by `image.import_progress`: `check` (the layout is complete, boot headers are 3 or 4, the
  kernel is an x86_64 bzImage), `copy` (into the images folder under its id), `index` (SHA-256 of every file, a
  `pack.json` marked `imported`, the Android version from the boot image header), then `boot` unless
  `check_boot: false`: a throwaway device boots the image once and is deleted.
- **The report** of the test boot is kept with the image and shown as `ImageInfo.check`: `boots`, `boot_ms`, the
  last boot `stage` reached and the `error` when it did not boot. An image that does not boot stays installed: the
  user decides.
- **API** (lea/1 1.1, optional members): `ImportParams.check_boot` (default `true`), `ImageInfo.check`, stage `boot`.

## Consequences

- The boot image reader moves to the service (Rust, crate `luz-images`); the pipeline keeps its Python one.
- An imported image has no `layers` feature unless its `pack.json` says so.
- `luzctl images import` and the manager's "Import image" use the same call.

## Evidence

The test of the work unit: the base Cuttlefish build the pipeline starts from, imported from its folder and from its
archive, boots in the check; a folder without a kernel is refused at `check`.
