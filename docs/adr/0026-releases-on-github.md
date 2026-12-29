# 0026 — Everything is released on GitHub; the Visual C++ runtime is a system prerequisite

- Status: accepted (publication track, WU-PUB-05; implementation in the release work)
- Date: 2026-12-20

## Context

ADR 0010 put the programs into GitHub releases and the official images on a server of the project. The owner wants
everything in one place, on GitHub, and the simplest legal position for a project run by one person.

GitHub releases take files under 2 GiB each, with no limit on a release's total size or on downloads (GitHub's
documentation). Measured 2026-12-20 on image `luz26`: 2.4 GB in all, the largest file `super.img` 2.22 GiB raw,
1.00 GiB compressed (zlib level 6, 114 s on the reference PC); the runtime pack 0.2.8 is 52 MB.

The runtime pack ships the Visual C++ runtime (`msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`) app-local as
Microsoft's "Distributable Code". Its terms oblige the distributor to bind end users to protective terms and to
indemnify Microsoft — obligations the project does not need: Microsoft distributes the same runtime itself, and most
Windows PCs have it.

## Decision

- **One place for every release: the GitHub releases of the public repository.** The programs (the Manager's
  installer, `luzd`, `luzctl`), the runtime packs and the images are release assets. An image's files are compressed;
  a file still above 2 GiB is split into parts. Each pack and image has its signed manifest (`docs/packs.md`: SHA-256
  of every file, the project's signature) as an asset; `luzd` verifies digests and signature before it uses anything.
  The sources of the GPL parts of an image (the kernel and the other GPL components) are assets of the same release,
  and its `sources_url` points to them.
- **Download addresses are a setting**, defaulting to the repository's release downloads, so a mirror can be added
  without a new version of the service.
- **No Microsoft files in our releases.** The Visual C++ runtime (x64) is a prerequisite of the system, installed with
  Microsoft's own Visual C++ Redistributable from Microsoft. `luzctl host check` reports whether it is there; the
  readiness check and the installer offer to install it — showing what runs, asking once (ADR 0000, rule 9 of the
  principles: user consent for system changes). `build_pack.py` stops copying the runtime and accepts these DLLs as
  system prerequisites; `LICENSES/LicenseRef-Microsoft-VC-Redistributable.txt` and `third-party/vc-runtime/` go away
  with it.
- Release builds are made by the maintainer, an individual, under the Visual Studio Community licence.

## Consequences

- No server or domain is needed for a release; downloads depend on GitHub's availability and speed. An image release
  is about 1–1.5 GB to download.
- A PC without the Visual C++ Redistributable needs one more administrator prompt at installation.
- The pack format gets compressed files and parts (a minor version of `pack.json`); `luzd` gets the download and
  verification of packs and images (an API contract first: `lea/1`).
- This record changes ADR 0010 ("official images … are downloaded from Luzarix's server") and the app-local Visual C++
  runtime of the runtime pack (`docs/packs.md`, `docs/third-party.md`) once implemented.
