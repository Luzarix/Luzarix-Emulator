# Releasing

For a maintainer: how a release of Luzarix Emulator is made. Everything a release carries is an asset of one GitHub
release ([ADR 0026](adr/0026-releases-on-github.md), [ADR 0028](adr/0028-downloads-from-releases.md)). Nothing is
published by itself.

## Versions

- Versions are `0.x.y`. While the major number is `0`, the product is **in development (`dev`)**: the release title
  and notes say so, and the catalog's `channel` is `dev`.
- One version in four files: `vmm/Cargo.toml` (`[workspace.package]`), `apps/manager/src-tauri/Cargo.toml`,
  `apps/manager/src-tauri/tauri.conf.json` and `apps/manager/package.json`. The tag is `v<version>`.
  `python apps/manager/scripts/build_installer.py --check-version v0.1.0` checks them; the release workflow does the
  same and stops when they differ.
- A runtime pack and an image have versions of their own ([`packs.md`](packs.md)).
- A version is used once. A published tag is never moved and its assets are never replaced.

## Before the first release

- The repository is `Luzarix/Luzarix-Emulator`. A fork sets its own as the default download source (`DEFAULT_SOURCE` in
  `vmm/crates/service/luz-library/src/downloads.rs`).
- The public half of the release signing key is in `PROJECT_KEYS` (`vmm/crates/service/luz-fetch/src/sign.rs`) since
  27 December 2026. A fork puts its own there, as `python tools/release/make_assets.py key <public key>` prints it.

The key is compiled in, so it is committed before the tag.

## Order

### 1. Tag

1. Give the version in [`CHANGELOG.md`](../CHANGELOG.md) its date instead of "(unreleased)"; set the
   version in the four files; refresh both `Cargo.lock` files; commit.
2. `check` on GitHub Actions is green for that commit, and `ci/check.ps1` passes on the maintainer's PC.
3. `git tag v0.1.0 && git push origin v0.1.0`.

### 2. Draft from Actions

[`release.yml`](../.github/workflows/release.yml) builds on a `windows-latest` runner and makes a **draft
release** with:

| Asset | What |
|---|---|
| `luzarix-emulator-<version>-x64-setup.exe` | The Manager's installer with `luzd`, `luzctl`, `luzvm` next to it |
| `luzarix-emulator-<version>-tools-windows-x86_64.zip` | `luzd`, `luzctl`, `luzvm` for people without the Manager; they need Microsoft's Visual C++ runtime (x64) installed |
| `SHA256SUMS` | SHA-256 of these two files (packs and images are covered by the signed catalog) |

The installer and the zip also carry `THIRD-PARTY-NOTICES.txt`, the licence texts of the Rust crates, npm packages,
C code and fonts inside the programs, written by
[`tools/release/third_party_notices.py`](../tools/release/third_party_notices.py).

The build fails when a program names a folder of the building computer (`--strict`), and when a component has no
licence that [`deny.toml`](../deny.toml) allows or no usable licence text.

A run by hand (Actions → release → Run workflow) builds the same files, keeps them as workflow artifacts and makes no
release: use it to try a change. A run again for the same tag replaces the programs of the draft; it refuses to touch
a published release.

### 3. Packs and images, on the maintainer's PC

The runtime pack needs the pinned third-party builds ([`host/`](../host/README.md),
[ADR 0019](adr/0019-third-party-binaries-from-pinned-sources.md)) and a valid Visual Studio licence (Community
is enough for an individual); images need the WSL pipeline ([`rom/`](../rom/README.md)).

[`tools/release/make_assets.py`](../tools/release/make_assets.py) turns a runtime pack folder and an image folder into
release assets: compressed files (parts of at most 1.9 GiB), a signed manifest for each, and the signed `catalog.json`.
It needs `pip install -r ci/requirements.txt`, and a disk with room for the assets.

```
python tools/release/make_assets.py pack <runtime pack folder> --release 0.1.0 --out <assets> --sources <its sources folder>
python tools/release/make_assets.py pack <image folder> --release 0.1.0 --out <assets> --sources <kernel sources>...
python tools/release/make_assets.py catalog --release 0.1.0 --channel dev --out <assets> --key-file <release key>
python tools/release/make_assets.py check --out <assets> --scratch <folder with room for the installed packs>
python tools/release/make_assets.py list --out <assets>
```

- An image's sources are three things: the kernel's own archives (`common`, `virtual-device`, `virtio-media` of
  `rom/kernel/sources.json`; the toolchains next to them are not sources and make the asset too large), the folder
  `rom/kernel` (our patches and configuration), and everything of `rom/pipeline/copyleft.json`: the programs and
  libraries of the image under GPL, LGPL, MPL or EPL. `python rom/kernel/fetch_sources.py <folder>
  [rom/pipeline/copyleft.json]` downloads the archives; with `rom/packages/luzarix-look/apps.json` as the list, those of
  the image's apps under the GPL. For a new source image `rom/pipeline/copyleft_notice.py` says
  what the list lacks.
- `pack` refuses a pack with GPL or LGPL parts and no `--sources`, and a pack or an image whose programs or kernel
  name folders or the name of this computer (the recipes in `host/` and `rom/kernel/` leave them out).
- `catalog --key-file <file>` signs with the release key, which the Secrets vault writes into a file outside the
  repository after the owner's approval; without the option the key is taken from the variable
  `LUZARIX_RELEASE_SIGNING_KEY`. A key that is not in `PROJECT_KEYS` is refused.
- `check` installs every pack through the service's own download code from a server on this computer.
- `list` prints the files to upload; it fails when something is missing, changed or not signed.
- To rehearse without the key: `catalog --rehearsal` signs with a key made for the run; `list` refuses that folder.
  [`tests/spikes/release/download_check.py`](../tests/spikes/release/download_check.py) then lets a `luzd` on an empty
  data folder download them as a user's does: no release yet, bad signatures, a broken file, a disk too small, a cancel,
  a server that goes away; with `--boot` a device starts from the result.

Every release carries a catalog and everything the catalog lists, also a release that only changes the programs: the
service reads the catalog of the newest release and takes a pack's files from that same release.

With them go the sources that the licences ask for, named by `sources_url` of the manifests: the kernel sources with
our patches and configuration next to each image, and the LGPL sources of the runtime pack (`sources/` written by
`host/runtime/tools/build_pack.py`).

### 4. Upload to the draft

```
python tools/release/make_assets.py list --out <assets>      # first: it must succeed
gh release upload v0.1.0 <assets>/*
gh release edit v0.1.0 --notes-file docs/releases/0.1.0.md   # the text of the release, written before the tag
```

Check in the release's page that every asset is there with its full name and size, `catalog.json` and
`catalog.json.minisig` included.

### 5. Check on a clean computer

First in the Windows Sandbox (a Windows feature, on Pro and Enterprise): a clean Windows 11 that is gone afterwards.
[`tests/spikes/release/sandbox_check.py`](../tests/spikes/release/sandbox_check.py) opens it, installs with the pages and
silently, opens the Manager, installs Microsoft's runtime, downloads a rehearsal release (step 3), upgrades over the
open Manager, uninstalls, and does the same as a user without administrator rights:

```
python tests/spikes/release/sandbox_check.py --setup <installer> --assets <assets of a rehearsal> --results <folder>
```

The sandbox has neither WebView2 nor the Visual C++ runtime. With the internet the setup and the Manager get both from
Microsoft, and a release needs a pass with it. A VPN with a kill switch leaves the sandbox without the internet; it can
stay on: with `--through-host [ADDRESS]` the sandbox gets no network at all and this computer makes its connections, the
way it makes its own ones, and with the VPN's address of this computer only from there. Such a pass also checks what is
said without the internet, before that way is opened. `--runtimes <folder>` with Microsoft's own installers
(`webview2-x64.exe`, `vc_redist.x64.exe`) is for a computer without the internet.

No Android runs in there, so the rest needs a real computer. A draft is visible only to maintainers, so download it on
the maintainer's PC (`gh release download v0.1.0`) and copy the files to a computer that never had the project, its
tools or the Visual C++ runtime.

1. The sums of the installer and the zip match `SHA256SUMS`.
2. To test the downloads before publishing, put the assets into a folder `latest/download/`, serve its parent with any
   static web server on the same computer, and write `{"download": {"source": "http://127.0.0.1:<port>"}}` into
   `%APPDATA%\com.luzarix.emulator\settings.json`, then restart the service (`luzctl service stop`). Plain HTTP is
   accepted for loopback addresses only.
3. Install as a normal user: the Manager itself asks for no administrator; the Visual C++ runtime is offered.
4. First run: the runtime pack and an image download, verify and install; `luzctl host check` reports no blocker.
5. A device is created, starts, takes input, shows its screen, reaches the network and stops.
6. Uninstall leaves the user's data.

When there is no such computer, do 1, 2, 4 and 5 on the maintainer's PC with a data folder of its own, so that nothing
installed there before is used. The release notes then say that the release has run on one computer only.

Afterwards remove the `download.source` line and restart the service.

### 6. Publish

The owner reads the notes and publishes with "Set as the latest release" on and "Set as a pre-release" off (the draft
is made that way): the service looks for the catalog at `releases/latest/download/`, and GitHub never counts a
pre-release or a draft as the latest. That the product is in development is said by the title, the notes and the catalog's `channel`.

Then, with no `download.source` line, repeat the first run (5.4 and 5.5) against the published release, on the computer or in
the data folder of step 5.

## What only the owner does

- Signs in to GitHub (`gh auth login`) and sets up the repository.
- Approves the generation of the release signing key, and its file, in the Secrets window (project `luzarix-emulator`).
  The key is never in the repository, in a workflow or in a log.
- Presses **Publish**.

The installer is not code-signed yet: Windows SmartScreen warns about it.

## Taking a bad release back

1. **Stop new downloads at once:** turn the release back into a draft (`gh release edit v0.1.1 --draft`). The previous
   published release becomes the latest one again. With no earlier release, downloads fail until there is one.
2. Say what was wrong: in the notes of the release that replaces it and in `CHANGELOG.md`.
3. Publish a **higher** version with the repair. Do not move the tag or replace assets under the old version: mirrors
   and copies keep them, and their sums are on record.
4. Tell users what to do. Installed programs do not update themselves, and an installed runtime pack or image stays:
   they install the new installer. For a bad pack or image they stop the service, delete its folder
   (`runtime-packs\<version>` or `images\<id>` under `%LOCALAPPDATA%\com.luzarix.emulator`, unless the settings
   name other folders) and download again.
5. A leaked signing key: take back every release it signed, generate a new key, and release programs that carry the new
   public half. Installed programs trust the old key until they are replaced. A security report follows
   [`SECURITY.md`](../SECURITY.md).
