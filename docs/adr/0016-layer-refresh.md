# 0016 — Refreshing a layer from a device (lea/1 1.3, LVMP 1.7)

- Status: accepted
- Date: 2026-12-03

## Context

A user's Google services package is as old as the day it was made. On a new device Google's apps update themselves
first ("Updating Google apps…" at the first Play Store start), which takes minutes and hundreds of megabytes every
time. A device that already updated them holds the newer APKs in `/data/app`. We never download Google's apps
ourselves (ADR 0009); the user's own device is the source.

## Decision

- **LVMP 1.7** (the agent reads, the runtime passes through): `agent.package.files {package}` → `{package, updated,
  files: [{name, size}]}` — the APKs of the package's active install (`pm path`: `base.apk` and its splits), `updated`
  when they are in `/data/app`; `agent.package.read {package, file, offset?, length?}` → `{data, eof}` — at most
  256 KiB of one of those files, base64. Nothing but the files `pm path` names for that package is read.
- **lea/1 1.3:** `layers.refresh {layer, device, name?}` → `LayerInfo` of a **new** layer. The device must run and use
  the layer. The service reads the layer's tree back from its image, and for every package of the layer that updated
  itself on the device puts the device's APKs into that app's folder (`base.apk` under the folder's name, the splits
  beside it; native libraries the APK keeps compressed are extracted, the old `lib/` goes), completes the
  privileged-permission allowlist again (the newer version may ask for more) and builds the new layer. Progress comes
  as `layer.add_progress` with `path` = the source layer's id and the stages `pull`, `read`, `check`, `build`.
- **Versions:** the old layer stays until the user deletes it (devices that use it keep working); the new one is named
  after the old one and the day (`Google services 2026-12-03`), its `source.name` names the layer and the device.
  Clients offer the newest layer of a kind for new devices.
- `luzctl layers refresh <layer> --from <device>`; the manager's Google services section has "Refresh from a
  device".

## Consequences

- New devices start with the apps the user's device already updated; nothing is downloaded by the emulator.
- The refresh reads hundreds of megabytes over the agent's channel (base64 in JSON lines): tens of seconds, once.
- Only apps of the layer are taken; apps the user installed are not.
