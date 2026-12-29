# 0047 — An Android system image of the user's over our board (lea/1 1.9)

- Status: accepted
- Date: 2026-12-24

## Context

ADR 0013 imports whole builds made for the board and left one level open: a system image alone. That is what most people
have who want another Android: a Generic System Image (GSI), from Google's CI or from others, made to run over any vendor
part that follows Project Treble. Our images have such a vendor part. What is missing is the way from a `system.img` to an
image the service can start, on a computer that has neither our build tools nor our signing key.

## Decision

- **`images.import` takes a system image** `{path, base, id?, check_boot?}`: `path` is a raw or sparse `system.img`, alone,
  packed with `gz`, or in a `zip` under that name; `base` is an installed image of ours, whose kernel, ramdisks, `vendor`, `odm`
  and board settings are used. The result is a new image with its own id (`android-<version>-x86_64-system` unless `id` names one),
  marked `imported`, with `made_of {base, base_version, system, build, notes}`. An image made this way is no base for another one.
- **How it is put together** (crate `luz-images`, no foreign tools, nothing mounted):
  - A new `super.img` with the partitions of the base, `system` replaced. `product` and `system_ext` of the base are left out
    when the image has its own: `/system/product` and `/system/system_ext` are folders then, links otherwise. That says
    it for every image; `skip_mount.cfg` only says it for some. An image that brings none keeps the base's, with a note in `made_of`.
    `system_b` of the base (compiled code of the base's own system) is left out.
  - The other files of the base are the same files on the disk (hard links), copies on a disk that has no links. That is why the
    base may not be deleted before what is made of it (`conflict`), and why the result takes little more than its `super.img`.
  - Verified boot: the image is the user's and nobody signed it for this board. Its `vbmeta` has verification off, and the
    board settings carry the sum of that `vbmeta`. The device says `orange`, as a phone with an open bootloader does; every device of
    the runtime does. Nothing is signed with a key of ours, and nothing pretends to be verified.
  - `userdata` is the empty template of the base.
- **Our agent in a foreign system.** It lives in our `product`, with the layers, the root switch, the input method, the overlays and
  the wallpapers, so a GSI starts without them: no clipboard, no text in every language, no files by dropping, no layers. The guest Vulkan
  driver is in `vendor` and stays; the cameras stay too, with their test picture. The features of the result are those of the base whose files are really there,
  and one more, `agent`. The runtime of an image without it does not wait: every call that needs the agent answers `not_supported` at
  once, with the detail `no_agent`. Touch, keys, the screen, sound, sensors and ADB do not need it.
- **No copies of a disk without the agent.** Clones and prepared start disks (ADR 0029) get their own Android ID from our part of the
  system. Without it every copy would be the same device to every app, so `devices.clone` and `images.prepare` answer `not_supported`.
- **Check before the work** (in seconds; a plain file is read and nothing written, a packed one is unpacked first). Each refusal is one
  sentence with the value found and the value needed:
  - the file system: ext4, or erofs without compression;
  - the architecture, by the file header of `/system/bin/init`: `x86_64`;
  - the Android version: a system may be newer than its vendor, never older;
  - the vendor interface: the system has the SELinux rules and the compatibility matrix for the level of the base's vendor part
    (`202604` for Android 17). Without the rules `init` stops the boot. There is no list of needed parts to compare: since Android 16
    the matrices have no required ones, the level is the check;
  - a folder in the root for every partition of the board that Android mounts there;
  - the space: in the partition table of the base, and on the disk (`resource`).

  Then the test boot of ADR 0013.
- **`luzctl images import system.img --base <image>`**, and the Manager's "Import image" asks for the base when the file is a system image.
- What such an image does is the user's responsibility (ADR 0009). We ship none, name none and download none.

## Not now

- **`xz`**, as other projects pack their images: the decoder we have keeps a whole block of the file in memory, gigabytes for a system
  image. The refusal says to unpack it first. `7z` and `zstd` answer the same.
- **Compressed erofs.** GSIs are ext4; reading the few files the check needs would take a decompressor for each of its formats.
- **Our agent as a layer** over a foreign system: layers are mounted by the agent's own start file, so something of ours in `vendor`
  would have to start first. It needs a change of the board image and SELinux rules for it.

## Consequences

- With it all four levels of own hardware and software exist: settings of a device, recipes (ADR 0033), a system image, a whole build.
- Identity stays what the user's image says; we change no property of it.
- The base's precompiled SELinux policy does not match a foreign system, so `init` compiles it at every boot: some seconds more.
- The SELinux rule that lets `init` mount our files over the vendor's camera settings is in our `product`, so the cameras of such an
  image do not show the host's pictures (no feature `camera_source`). Moving the rule to `vendor` belongs to the image pipeline.
- A new major version of Android's vendor interface needs a test with a GSI of that version; it belongs to the image pipeline's checks.
