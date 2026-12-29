# 0012 — Layers: a user's package over the image (lea/1 1.1, luz-config 1.2, lvmp 1.5)

- Status: accepted
- Date: 2026-12-03

## Context

ADR 0009 keeps Google's apps out of what we ship: a user who needs Google services brings a package of them
(LiteGapps, MindTheGapps and the like) and the emulator puts it into the devices the user chooses. The same need
exists for any set of system apps a user wants on a device without building an image. Two ways were tried on a
real device (Android 17, our kernel):

- **An image variant** — the image pipeline adds the package to `product` and signs the image again. It works, but
  needs the pipeline's Linux tools and our AVB key on the user's machine.
- **A layer per device** — the package's files as a separate read-only erofs disk, mounted by the guest as the lower
  layer of an overlayfs over the partition it belongs to. GmsCore, GSF and Play Store came up as privileged system
  apps of `product` / `system_ext`; Play Store opened at its sign-in screen. The package's own allowlist of
  privileged permissions missed four permissions its apps request, which stops `system_server` while
  `ro.control_privapp_permissions` is `enforce`.

## Decision

- **A layer** is a read-only erofs image the service builds from a user's package: trees for `product` and
  `system_ext`, every file owned by root, `0644` (folders `0755`), labeled `system_file`. The service completes the
  privileged-permission allowlist: for each app under `priv-app`, the permissions its manifest requests that the
  package's XMLs do not allow go into `etc/permissions/privapp-permissions-luzarix-layer.xml` of that partition.
- **Sources** of `layers.add`: a LiteGapps archive (`files/files.tar.xz` with `<arch>/<api level>/system/…`), a
  flashable archive or a folder with `system/product`, `system/system_ext`, `product/` or `system_ext/`. A layer
  records the architecture and API level it was built for; a device may use it only with a matching image.
- **Kind**: `google_services` when the layer carries `com.google.android.gms`, `files` otherwise. Clients show the
  limits of `google_services` with it: the device is not Play Protect certified; apps that need Play Integrity do not
  run; signing in may need the device's registration (below).
- **The image** (from `luz20`) mounts the layers a device has at boot, before `system_server` starts: the runtime
  attaches them as read-only disks after the OS disk and names them in `androidboot.luzarix.layers`. The image and
  its AVB chain stay as signed; a layer is outside the chain and is the user's content.
- **API `lea/1` 1.1**: group `layers` — `layers.list`, `layers.add {path, name?}` (progress events), `layers.delete
  {layer}` (`conflict` while devices use it); events `layer.added`, `layer.removed`, `layer.add_progress`.
- **`luz-config` 1.2**: `layers` — ids of the device's layers, lowest first; a change needs the device stopped, as
  every config change.
- **LVMP 1.5**: `agent.google.id` → `{gsf_id}` — the device's Google Services Framework id once it has checked in
  (`null` before), read by the agent. The manager copies it and opens Google's registration page for uncertified
  devices only when sign-in asks for it.

## Consequences

- The service gains a builder (erofs writer, archive readers, an APK manifest reader) in the crate `luz-layers`
  (group `service`), and a layer store `<data>/layers/<id>/` (`layer.img`, `layer.json`).
- Images before `luz20` ignore layers: the service refuses to start a device with layers on such an image
  (`invalid_params` names the image).
- We never download a package and never patch one beyond the allowlist completion; no change of the device's
  identity, no attestation workaround (ADR 0009).

## Evidence

`tests/spikes/m04-gms/layer_session.py` (LiteGapps x86_64 Android 17 lite 2026-10-01 on images luz18 and luz19):
packages SYSTEM + PRIVILEGED, no `system_server` stop after the allowlist completion, Play Store at "Sign in".
