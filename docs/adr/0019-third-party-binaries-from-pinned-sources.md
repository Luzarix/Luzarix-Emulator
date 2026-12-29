# 0019 — Third-party binaries of the runtime pack are built from pinned sources

- Status: accepted (publication track, WU-PUB-01: licences, supply chain)
- Date: 2026-12-18

## Context

The runtime pack (`docs/packs.md`) ships binaries that are not our code. Until now some of them were inputs of the
A9 spike, taken as they came:

- `libslirp-0.dll` is the prebuilt that crosvm's build downloads. Its recipe (`third_party/libslirp-rs/
  upload_libslirp.ps1` in crosvm) installs the newest MSYS2 of the day and links GLib, gettext's libintl and
  libiconv **statically** into the DLL. The DLL found in the pack carries GLib 2.72.3, libintl and libiconv built by
  four different GCC releases of MSYS2 packages (11.2, 12.1 ×2, 12.2), with MSYS2's own patches. All three are
  LGPL-2.1-or-later: whoever distributes the DLL owes the corresponding source of exactly those parts, and nobody
  can say any more which package revisions went in.
- SwiftShader (`lib64/vulkan`, mode `host-cpu`) is the library of a Chrome for Testing download.
- `r8Brain.dll` was a debug build until 2026-12-16; it is now built by `host/r8brain/build.ps1` (MIT, pinned tag).

A public emulator (ADR 0010) must be able to rebuild and explain every byte it ships, and meet copyleft terms
exactly, not approximately.

## Decision

- **Every third-party binary of the runtime pack is built by a recipe of this repository** (`host/<component>/
  build.ps1` + `README.md`) from a pinned source: a commit or a release archive with its SHA-256. No prebuilt
  downloads in a release pack. Exception: the user's own GPU driver. (The Visual C++ runtime was another one until
  ADR 0026 made it a system prerequisite; the pack no longer carries it.)
- **libslirp: our own build** (`host/libslirp`): libslirp at a pinned tag, GLib at a pinned tag with the meson
  subprojects it needs, built with the same toolchain as gfxstream (clang-cl, MSVC ABI) into `libslirp-0.dll` and
  the import library `libslirp.lib` that crosvm's `net_util` links (crosvm's prebuilt download replaced by a local
  folder, a crosvm patch). **GLib and its LGPL dependencies stay separate DLLs** in the pack, so the LGPL parts are
  files a user can replace (LGPL-2.1 section 6 b), rather than being linked into libslirp.
- **SwiftShader: our own build** (`host/swiftshader`) at a pinned commit; the recipe writes `swiftshader.json`
  (commit, build options) next to the library, and the pack carries the licence texts of its `third_party` parts.
- **Licences in the pack**: `pack.json` names every licence with its components (`build_pack.py` `LICENSES`); every
  (L)GPL entry has `sources_url` (`pack.schema.json` already requires it): the exact source archives the recipes
  used are published at `<runtime>/<version>/sources/` with each release. The licence texts go into the pack.
- **Guard**: `build_pack.py` refuses a pack with a binary that no recipe built — crosvm's MSYS2 libslirp (detected by
  its MSYS2 compiler marks) and a SwiftShader without `swiftshader.json` — unless `--allow-spike-inputs`, which only
  development packs use (the same rule as `--allow-debug-runtime`).

## Consequences

- Until `host/libslirp` and `host/swiftshader` exist, every pack is a development pack (built with
  `--allow-spike-inputs`); a release pack cannot be built by mistake.
- Two more recipes to keep current (GLib and SwiftShader updates follow their security releases); in exchange the
  pack is reproducible and its notices are exact.
- crosvm needs one more patch (the libslirp folder instead of the download); its upstream TODO asks for the same
  ("build libslirp locally on windows from build.rs").
- The toolchain of the recipes moves off the browser's Chromium tree: a copy of LLVM 23.1 (clang-cl, lld-link,
  llvm-lib, llvm-rc, llvm-mt and the clang resource folder) is used today; a pinned portable LLVM download before
  release.

## Evidence

- Strings of the pack's `libslirp-0.dll` (2026-12-18): source paths `../glib-2.72.3/glib/*.c`, `libintl_*` symbols,
  `_libiconv_version`, and `GCC: (Rev6, Built by MSYS2 project) 11.2.0`, `(Rev2 …) 12.1.0`, `(Rev3 …) 12.1.0`,
  `(Rev1 …) 12.2.0`.
- crosvm `net_util/build.rs`: downloads `libslirp-0.dll` + `libslirp.lib` (prebuilts version 1) and links the
  import library; MSVC target needs only those two files.
- `build_pack.py` without the flag on the current inputs: two errors (libslirp, SwiftShader); with it, pack 0.2.3.

## Update 2026-12-19: the recipes exist

- `host/libslirp`: libslirp v4.9.8, GLib 2.90.3 (PCRE2 10.46 linked into it), proxy-libintl 0.5, built with **MSVC**
  (GLib's own Windows toolchain; the MSVC ABI is what mattered) and pinned meson / ninja; DLLs `slirp-0.dll`,
  `glib-2.0-0.dll`, `intl-8.dll`, `libslirp.lib`, licence texts, the exact source archives, stamp `libslirp.json`.
  crosvm patch 0013 (`LUZ_LIBSLIRP_DIR`) links it; `build_pack.py --libslirp` ships it with its licences
  (`third-party/libslirp/`, LGPL entries with `sources_url`). Dev pack 0.2.5 is the first without crosvm's prebuilt.
- `host/swiftshader`: SwiftShader `8c473a11` (2026-12-17), MSVC, target `vk_swiftshader` only, stamp
  `swiftshader.json`, licence texts of the parts linked in.
