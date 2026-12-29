# Packs: runtime and Android images

Delivery is a pack on demand: the code ships with Luzarix, and at the first device creation the
engine downloads the runtime pack of the host and one Android image pack. Each pack has a manifest.

- Schema: [`pack.schema.json`](pack.schema.json). Examples:
  [`examples/pack-image-android-17-x86_64-none.json`](examples/pack-image-android-17-x86_64-none.json),
  [`examples/pack-runtime-windows-x86_64.json`](examples/pack-runtime-windows-x86_64.json).
- Integration with the engine pack catalog: stage A6.

## Manifest

| Member | Runtime pack | Image pack |
|---|---|---|
| `luz_pack` | `"1.<minor>"` | the same |
| `id`, `version` | `runtime-<os>-<arch>`, `0.1.0` | `android-<version>-<arch>-<variant>`, `2026.12.1` |
| `platform` | host `os` and `arch` | guest `arch` |
| `lvb` | `lvb/1` minors the runtime implements | `lvb/1` minors the image works with |
| `requires.runtime` | — | lowest runtime version |
| `android` | — | version, API level, variant (`none`, `gapps`, `microg`), source build (branch, target, build id), name of the vault entry of the signing keys; 1.1: `features` — what the image's own software supports (`layers`: it mounts a device's layers, ADR 0012; `layer_setup`: it applies the properties, settings, scripts and user apps of a layer made from a recipe, ADR 0033; `guest_vulkan`: the board's own guest Vulkan driver serves the GPU mode, ADR 0020; `root_switch`: it closes root for a device with `root: false`, ADR 0030; `camera_source`: its cameras show what the runtime sends them, ADR 0038; `video_decoding`: its codec service has videos decoded by the computer, ADR 0041; `resting_frame_signal`: its frame signal rests while nothing is drawn, ADR 0054; `agent`: it has the Luzarix agent — an image with `made_of` and without this feature has none, any other image has it, ADR 0047; `app_clock` and others: an app of the image that a device has only when its owner picks it, ADR 0051) |
| `runtime` | 1.3: `features` — what this pack's programs can do that those of an older pack cannot (`memory_return`: memory the guest frees goes back to the host, ADR 0034; `host_sound`: crosvm hands the device's sound to its runtime, ADR 0036; `input_from_file`: crosvm makes input devices from a description, such as the gamepad, ADR 0042; `snapshots`: a running device can be saved and go on later, ADR 0040); `build_pack.py` reads them from the programs | — |
| `made_of` | — | 1.3: only in an image made on this computer of a user's system image and an installed image (ADR 0047): `base`, `base_version`, `system` (the user's file), `build`, `notes` |
| `files` | at least `luzvm` (the VM process: today crosvm with the Luzarix patches; built by `host/runtime/tools/build_pack.py`, ADR 0018); `luz-net.exe` (role `other`, ADR 0024) when the pack has the own network stack | at least `kernel`, `initramfs`, `super` |
| `licenses` | SPDX and components | the same; every GPL entry has `sources_url` |

Each file: relative `path`, `role`, `https` `url`, `sha256`, `size_bytes`, `compression` (`none`, `zstd`).
`sha256` and `size_bytes` are those of the installed file.

An image with the project's wallpapers has `wallpapers.json` beside its manifest: `variants` (the names a device's
configuration may give), `calm` (those a new device gets by chance; absent: any of `variants`), `sizes` and `files`.

### Released packs (since `luz_pack` 1.2, [ADR 0028](adr/0028-downloads-from-releases.md))

- `url` may be a name relative to the manifest's own address (`android-17-x86_64-luz-2026.12.6.super.img.zst`): a
  release folder copied to a mirror works unchanged. Example:
  [`examples/pack-image-android-17-x86_64-luz-release.json`](examples/pack-image-android-17-x86_64-luz-release.json).
- `download` `{sha256, size_bytes, parts?}`: the downloaded file when it differs from the installed one — compressed
  with zstd, or split into `parts` `[{url, sha256, size_bytes}]` of at most 1.9 GiB each (GitHub's asset limit is
  2 GiB). The parts joined in order are the downloaded file; the file's own `url` is then not fetched.
- Every manifest has a detached minisign signature `<manifest>.minisig` next to it (Ed25519; `luzd` accepts both
  `Ed` and the pre-hashed `ED`). The key is the project's release key; `download.trusted_keys` adds keys.

[`tools/release/make_assets.py`](../tools/release/make_assets.py) makes the released form of a pack folder and the catalog
([releasing.md](releasing.md), section 3).

## Catalog (`luz_catalog` 1.0)

One asset `catalog.json` (+ `catalog.json.minisig`) per release lists what the release carries. Schema:
[`catalog.schema.json`](catalog.schema.json); example: [`examples/catalog-release.json`](examples/catalog-release.json).

| Member | What |
|---|---|
| `luz_catalog`, `release`, `channel`, `published` | `"1.<minor>"`; the release's version (tag `v<release>`); `dev` or `stable`; date |
| `items[]` | `kind`, `id`, `version`, `description`, `platform`, `android` (images), `requires.runtime` (images), `manifest` (relative or https), `manifest_sha256`, `size_bytes` (installed), `download_bytes` |

**Where from.** The setting `download.source` (default
`https://github.com/Luzarix/Luzarix-Emulator/releases`): the newest release's catalog is `<source>/latest/download/catalog.json` (GitHub
redirects to the newest release), a version's `<source>/download/v<release>/catalog.json`. Plain `http://` is
accepted for loopback addresses only.

**How `luzd` installs** (lea/1 1.8 `images.pull`, `runtime.pull`): catalog → its signature → the manifest, its
SHA-256 from the catalog and its signature → a check that the disk has room for the rest of the pull at its
largest (everything downloaded and the files unpacked so far; `resource` names what is needed, before anything
is downloaded) → every file into a staging folder `.pull-<id>-<version>` next to the target, resumed with
`Range`, each part and the joined file hashed while they stream, zstd decoded, the installed file hashed → the
folder renamed into place: `<images>/<id>/` for an image, `<data>/runtime-packs/<version>/` for a runtime pack.
A mismatch deletes that file and names its URL (`download` error); the staging folder of a broken or cancelled
pull is kept for the next attempt.

## Rules

1. Every file is checked against `sha256` after download and before every use of a new version; a mismatch
   deletes the file and reports the URL. A manifest or catalog is used only with a valid signature of a trusted key.
2. File paths are unique and stay inside the pack folder.
3. A runtime can boot an image when the arches match and the `lvb` ranges overlap with the same major
   (`tests/contracts/pack_rules.py`, `compatible`).
4. Packs are installed on `C:` (active work) or kept on `G:` (storage); never on `M:`.
5. A pack is updated only while its devices are stopped; running devices keep the old version until they restart.
6. Signing keys never appear in a manifest — only the name of the key (`key_id`).

## Versioning

`luz_pack: "1.<minor>"`. Minor: optional members. Major: new schema file and an ADR. Pack `version` values are
compared as dotted numbers.
