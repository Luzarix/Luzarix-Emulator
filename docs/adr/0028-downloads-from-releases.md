# 0028 — Downloads of runtime packs and images from the releases (lea/1 1.8, luz_pack 1.2, luz_catalog 1.0)

- Status: accepted (release 0.1.0, task D; carries out ADR 0026)
- Date: 2026-12-23

## Context

ADR 0026 put every program, runtime pack and image into the GitHub releases of the public repository, with
compressed files, parts for files above 2 GiB, a signed manifest per pack and image and the SHA-256 of every file;
`luzd` verifies before use, and the download addresses are a setting. lea/1 reserved `images.pull` (ADR 0011). The
Manager's first run needs a runtime and one image without the user downloading anything by hand. This record fixes
the formats on the release side and the contract on the service side.

## Decision

- **Compression: zstd** (`compression: "zstd"`, a member `pack.json` 1.0 already names). It decompresses faster than
  zlib at a smaller size (zstd's published benchmarks), and `luzd` decodes it with a pure-Rust decoder (`ruzstd`, MIT): no
  C build. The release tool compresses at level 19 (window 8 MiB, within what the decoder accepts) unless told
  otherwise; the measurement of time and size per level on a whole image is still to be made (`docs/performance.md`).
- **Parts.** A file whose compressed form is above 1.9 GiB is split into parts of at most 1.9 GiB (GitHub takes
  assets under 2 GiB), named `<file>.001`, `<file>.002`, …; each part has its SHA-256 and size, and so has the whole
  compressed file and the installed file.
- **Signatures: minisign (Ed25519).** Every JSON document `luzd` trusts — the catalog and each manifest — has a
  detached `<name>.minisig` next to it. `luzd` verifies with `minisign-verify` (MIT, no dependencies); both signature
  algorithms of minisign are accepted (`Ed` over the document, `ED` over its BLAKE2b-512). The project's public key is
  compiled into `luzd`; the setting `download.trusted_keys` adds keys (development, a private mirror). A file is
  trusted only through a signed document that names its SHA-256.
- **The catalog** (`luz_catalog` 1.0, `docs/packs.md`, schema `docs/catalog.schema.json`): one asset `catalog.json`
  (+ `.minisig`) per release listing its runtime packs and images: kind, id, version, platform, Android version and
  API level, sizes, `requires.runtime`, the manifest's asset name and its SHA-256. The newest release's catalog is
  `<source>/latest/download/catalog.json` (GitHub redirects `releases/latest/download/<asset>` to the newest release);
  a version's is `<source>/download/<tag>/catalog.json`. A pack's manifest and files are assets of the release whose
  catalog lists it.
- **`pack.json` 1.2** (optional members): `url` may be a name relative to the manifest's own address, so a mirror
  that copies a release folder serves it unchanged; `download` `{sha256, size_bytes, parts?}` describes what is
  downloaded when it differs from the installed file (compressed, or split into `parts` `[{url, sha256,
  size_bytes}]`); `sha256` and `size_bytes` stay those of the installed file.
- **The source is a setting**: `download.source` in `settings.json`, defaulting to the repository's release
  downloads `https://github.com/Luzarix/Luzarix-Emulator/releases`.
  Plain `http://` is accepted only for loopback addresses (tests, a local mirror).
- **Download** (crate `luz-fetch`, service layer): HTTPS with the operating system's TLS (`ureq` with `native-tls`),
  redirects followed, a download resumes with `Range` from what a broken one left, every part and file hashed while
  it streams, a mismatch deletes the file and names its URL. Files are written into a staging folder next to their
  target (`.pull-<id>-<version>`) and the folder is renamed into place once every file is verified: an image into the
  images folder (`<images>/<id>/`, replacing an older version only while no running device uses it), a runtime pack
  into `<data>/runtime-packs/<version>/`. A pull can be cancelled; its staging folder stays for the next attempt.
- **lea/1 1.8** (optional additions):
  - `catalog.list {refresh?}` → `Catalog`: the newest release's catalog, kept until `refresh`, each item marked
    `installed`.
  - `images.pull {image, version?}` → `ImageInfo`; `runtime.pull {version?}` → `RuntimeInfo` (the newest catalog
    item for this host without `version`); both return once installed; `busy` while the same item is pulled.
  - `runtime.list` → `{runtimes, in_use?}`: the installed runtime packs, newest first, and the one devices start with.
  - `pull.cancel {item}` → `{}`: ends a running pull; the pull's call fails with `cancelled`. A pull also ends with the
    connection that asked for it (as a screen stream does, ADR 0023): Ctrl-C of `luzctl`, a client that ended.
  - `service.info` `problems` `[{id, message}]`: what is missing for devices to start (`runtime_program`,
    `runtime_pack`, `images_folder`); empty when they can. `images_dir`: the folder images are installed into.
  - `network.operators {country?}` → `{countries}`: the operator catalog. A client reads neither from the runtime's files any more.
  - Event `pull.progress {item, kind, stage, percent, bytes, total}` — stages `manifest`, `download`, `unpack`,
    `install`; at most twice a second and on every stage change.
  - Error kinds `download` (-32011, retryable: the network, the source's answer, a digest or signature that does not
    match; `detail` names the address) and `cancelled` (-32012).
- `luzctl catalog [--refresh]`, `luzctl images pull <image> [--version V]`, `luzctl runtime list|pull [--version V]`,
  `luzctl pull cancel <item>` and `luzctl network operators` use the same calls; a pull's progress goes to stderr.
- **The runtime pack in use**: the setting `crosvm`, else the development checkout's `local.json`, else the newest
  installed pack, looked up at every device start — a pull needs no restart of the service, a running device keeps the
  pack its `device.json` names. Without the development runtime `luzrt` (every installed copy) devices run on the
  `luzvm` next to `luzd`. Every member of `settings.json` is optional; images default to `<data>/images`.

## Consequences

- The release signing key is generated in the Secrets vault (project `luzarix-emulator`) with the owner's approval;
  its public half is compiled into `luzd`. Until then tests sign with a key made in the test.
- An older `luzd` does not download; a manifest 1.2 is read by it like 1.1 (installed files are unchanged).
- Downloads depend on GitHub's availability; a mirror is one setting.
- Pulling an image needs room for the compressed and the installed files at once (about 3.5 GB for `luz26`).

## Evidence

Tests of `luz-fetch` against a loopback HTTP server written in the test: resume after a cut connection, parts,
zstd, a wrong digest and a wrong signature refused, a cancelled pull leaving its staging folder. The service's methods
and `luzctl` over the same loopback release (`luz-server/tests/pull.rs`, `luzctl/tests/pull.rs`), and the assets of
`tools/release/` pulled by `luz-fetch` (`tests/tools/test_make_assets.py`).
