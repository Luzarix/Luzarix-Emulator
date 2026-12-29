# Third-party components

An inventory of everything that is not Luzarix code and ends up in a release: the runtime pack, the programs, the
device image. It is the source list for the `NOTICE` file and the generated licence reports; it is **not** the notice
itself. Licence identifiers are SPDX. Counts come from the lock files of 2026-12-16.

## Runtime pack (Windows x86_64, `docs/packs.md`)

| Component | Version / pin | Licence | Where it comes from | Notes |
|---|---|---|---|---|
| crosvm with the Luzarix patches (`host/crosvm/patches`) | upstream `4cfcb4055c62…` + patches 0001–0014 | BSD-3-Clause | ChromiumOS source; the patches are ours under the same licence | 159 third-party Rust crates in the workspace (all with an MIT / Apache-2.0 / BSD / ISC / Zlib / Unlicense option; `r-efi` is MIT OR Apache-2.0 OR LGPL-2.1-or-later) |
| gfxstream host backend (`gfxstream_backend.dll`) | `d13e5bf96b75…` + patches 0001–0003 (`host/gfxstream/patches`) | Apache-2.0; files taken from Mesa and Vulkan headers under MIT / Apache-2.0 | github.com/google/gfxstream | Built from source (`host/gfxstream/build.ps1`); links only its own libraries plus header-only parts of its `third_party/` (Vulkan headers, stb, glm, renderdoc app header, drm / opengl / x11 headers) |
| SwiftShader Vulkan (`lib64/vulkan/vk_swiftshader.dll`) | commit `8c473a111d30…` (2026-12-17) by `host/swiftshader/build.ps1`; dev packs up to 0.2.5 still carry the Chrome for Testing 158 library (spike input) | Apache-2.0, with the licences of the parts linked in (LLVM 10: Apache-2.0 WITH LLVM-exception; marl, SPIRV-Tools, astc-encoder: Apache-2.0; SPIRV-Headers: MIT) | swiftshader.googlesource.com | ADR 0019: MSVC, target `vk_swiftshader` only, `swiftshader.json` stamp, licence texts into the pack (`third-party/swiftshader/`); first build not finished yet; `build_pack.py` refuses a library without the stamp unless `--allow-spike-inputs` |
| libslirp (`slirp-0.dll`, with `glib-2.0-0.dll` and `intl-8.dll`) | libslirp v4.9.8 (`73e7e5f59296`), GLib 2.90.3, PCRE2 10.46 (static in GLib), proxy-libintl 0.5 | libslirp BSD-3-Clause; GLib LGPL-2.1-or-later; PCRE2 BSD-3-Clause WITH PCRE2-exception; proxy-libintl LGPL-2.0-or-later | built by `host/libslirp/build.ps1` (MSVC, meson pinned) from the pinned archives; crosvm links it through patch 0013 | ADR 0019: the LGPL parts are separate DLLs; licence texts in the pack (`third-party/libslirp/`), the exact source archives published under the pack's `sources_url`. Packs up to 0.2.4 carried crosvm's MSYS2 prebuilt `libslirp-0.dll` (GLib 2.72.3, libintl, libiconv linked in statically); `build_pack.py` refuses it without `--allow-spike-inputs` |
| luz-net (`luz-net.exe`, the device's own network stack, ADR 0024) | ours (`host/netstack`), Go 1.27.4; gVisor `6fcb1ebe3be3` (go branch, 2026-12-19), go-winio v0.6.4, google/btree v1.1.2, golang.org/x/sys v0.51.0, x/time v0.15.0, x/exp `6ae5c78190dc` | ours Apache-2.0; Go and golang.org/x BSD-3-Clause; gVisor and btree Apache-2.0; go-winio MIT | built by `host/netstack/build.py` (`luz-net.json` stamp, licence texts of everything linked, as `go version -m` lists it) | `build_pack.py --netstack` copies the binary and `third-party/luz-net/`; packs from 0.2.8 |
| r8brain-free-src (`r8Brain.dll`) | `version-6.5`, `3c930bf6825c` | MIT | github.com/avaneev/r8brain-free-src; built by `host/r8brain/build.ps1` | No patches; own wrapper `DLL/r8bsrc.cpp` of the same project |

Not shipped: the Visual C++ runtime (`msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`) is a prerequisite of the
system (ADR 0026), installed by Microsoft's own Visual C++ Redistributable; `luzctl host check` reports it (`vc_runtime`).

## Licence texts and headers

`LICENSE` is the Apache-2.0 text; `LICENSES/` holds one text per licence the tree uses (Apache-2.0, BSD-3-Clause,
GPL-2.0-only, MIT, the brand notice). Every file names its licence in an SPDX header or, when it cannot take a comment
(patches, JSON, images, third-party files), in `REUSE.toml`; `ci/spdx.py` (part of `ci/check.ps1`) fails on a file
without one, and `python ci/spdx.py --add` writes the default header (Apache-2.0). The runtime pack carries its own
texts in `third-party/` (`host/runtime/tools/build_pack.py`). `NOTICE` is the short list for people.

## Programs

| Program | Rust crates (third-party) | Other | Notes |
|---|---|---|---|
| `luzd`, `luzctl`, `luzvm` (`vmm/`; since 2026-12-23 also TLS and WebSocket of ADR 0031: `rustls`, `rustls-webpki`, `aws-lc-rs` with `aws-lc-sys`, `rcgen`, `pem`, `tungstenite`; since 2026-12-24 `opus-pure` 0.2.6 (BSD-3-Clause, Opus of ADR 0043); not in the count) | 66: MIT 63, Apache-2.0 55, Unlicense 2, CC0-1.0, MIT-0, BSD-3-Clause, Unicode-3.0, Zlib (one crate each) | — | `cargo deny check` runs on every Rust workspace in `ci/check.ps1` with one policy, `deny.toml` at the root: permissive licences only, other licences as exceptions for named crates |
| Emulator Manager (`apps/manager`) | 368 | 87 production npm packages: MIT 81, OFL-1.1 2, Apache-2.0 1, Apache-2.0 OR MIT 1, ISC 1, 0BSD 1 | MPL-2.0 crates (`cssparser`, `cssparser-macros`, `selectors`, `dtoa-short`, `option-ext`; exceptions in `deny.toml`): file-level copyleft, keep their licence text and source link; Unicode-3.0 (`icu_*` family); fonts Geist and Geist Mono are OFL-1.1 (licence text goes with the app); the country flags (`src/shared/fonts/country-flags.woff2`) are the font of country-flag-emoji-polyfill 0.1.10 (TalkJS, MIT) with the pictures of Twemoji (CC-BY-4.0, named in `NOTICE` and in the notices of a release) |
| Guest agent `luzarix-agentd` | 17 | — | MIT 16, Apache-2.0 13, Unlicense, BSD-3-Clause |
| `luzarix-binfmt-arm64` | 1 (`libc`) | — | MIT OR Apache-2.0 |

Python is a development tool: `psutil`, `pytest`, `jsonschema` and `PyYAML` (`ci/requirements.txt`) are in no release.
Client libraries: `clients/typescript` depends on `ws` 8.23.4 (MIT) for Node; its browser entry has no dependency.
`clients/python` imports `websockets` (BSD-3-Clause, installed by the user, not distributed) for the network only.

## Device image

| Part | Version / pin | Licence | Notes |
|---|---|---|---|
| Android Open Source Project, Cuttlefish x86_64 build | build 16968706, Android 17 CP2A.260605.016 | Apache-2.0 for most of AOSP; every other component under its own licence | The image carries its notice files (`NOTICE.xml.gz` of each partition). What asks for its source (GPL, LGPL, MPL, EPL: `e2fsprogs`, `iptables`, `libcore`, the WebView's Blink and FFmpeg and others) is listed with exact revisions in `rom/pipeline/copyleft.json`; a release publishes the source of all of it |
| Linux kernel and modules (own build) | GKI 6.12.74 plus Luzarix patches / config fragments (`rom/kernel`) | GPL-2.0-only | Source of the exact build must be offered with the image |
| `LuzarixHomeScreen.apk` (`rom/packages/luzarix-overlays/home-screen`, ADR 0051) | this repository | ours Apache-2.0; the list of grids is Launcher3's of AOSP `android17-release`, © The Android Open Source Project, Apache-2.0 | An overlay of resources, no code |
| `libluzcamio.so` (`rom/packages/luzarix-camera`, ADR 0038) | this repository, NDK r30 static libc++ | ours Apache-2.0; libc++ Apache-2.0 WITH LLVM-exception | A copy of the image's own camera HAL library (AOSP, Apache-2.0) is linked to it; the change is described in the ADR |
| `libluzh.so` (`rom/packages/luzarix-composer`, ADR 0054) | this repository, NDK r30 | ours Apache-2.0 | A copy of the image's own composer service (AOSP, Apache-2.0) loads it first; only the name of one library in its list differs |
| Copies of Android's codec libraries in `/vendor/lib64/luzarix-video` (`rom/packages/luzarix-video`, ADR 0041) | the image's own module `com.android.media.swcodec`, 38 files, unchanged | Apache-2.0 | The board's codec service runs on them; their notices are those of the image |
| `android.hardware.media.c2-default-service` (`rom/packages/luzarix-video`, ADR 0041) | this repository, NDK r30, headers of AOSP `android-17.0.0_r1` (`sources.json`) | ours Apache-2.0; headers Apache-2.0 | |
| Digitalis (arm64 → x86_64 translation, based on Berberis) | tag `android17-2026-11-23-5d66dd11`, 77 files | Apache-2.0 (repository); Berberis © Google LLC, Apache-2.0 | github.com/DigitalisX64/digitalis; the prebuilt set includes arm64 guest libraries from AOSP (their own notices apply) |
| Apps of the device: Fossify Phone, Messages, Contacts, Gallery, File Manager, Clock, Calendar, Calculator, Notes, Music Player, Voice Recorder (ADR 0051) | versions and SHA-256 in `rom/packages/luzarix-look/apps.json` | GPL-3.0-only | The authors' own signed builds, unchanged; github.com/FossifyOrg. A release publishes their sources at the exact revisions |
| GrapheneOS Camera (ADR 0051) | 95, `rom/packages/luzarix-look/apps.json` | MIT | The authors' own signed build, unchanged; github.com/GrapheneOS/Camera |
| Chromium: the device's browser (ADR 0051; unchanged but for the signature, which is ours), WebView (optional layer) | stable 159.0.8154.58 (`rom/packages/luzarix-webview/webview.json`) | BSD-3-Clause plus the licences of Chromium's third-party code | `LICENSE.chromium` is kept next to the package; the full list is the `about:credits` page of the build |
| Guest gfxstream Vulkan driver (`rom/packages/luzarix-gfxstream-vk`, ADR 0020) | Mesa `8be58d95`, libdrm 2.4.133, NDK r30 static libc++ | MIT (Mesa, libdrm; gfxstream guest MIT / Apache-2.0), minigbm header BSD-3-Clause, `gralloc_cb_bp.h` Apache-2.0, libc++ Apache-2.0 WITH LLVM-exception | Built from pinned sources (`driver.json`); in the image at `/vendor/lib64/hw/vulkan.ranchu.so` with its `NOTICE` (`/vendor/etc/luzarix-gfxstream-vk/`), serving the GPU mode |
| `luzarix-ui`, `luzarix-ime`, framework overlays, `luzarix-agentd`, `luzarix-binfmt` | this repository | Apache-2.0 (planned, ADR 0010) | |
| Brand wallpapers and icons | the brand export (not in the source tree except the manager's icons and previews) | all rights reserved (`LicenseRef-Luzarix-Brand`) | Not part of an Apache-2.0 grant; [`TRADEMARKS.md`](../TRADEMARKS.md) |
| Operator catalog | `pbakondy/mcc-mnc-list` `97bc16525…` | MIT | Notice in `vmm/crates/services/luz-signals/data/NOTICE.operators` |
| Modem profile and AT dialect | Cuttlefish `modem_simulator` | Apache-2.0 | Notice in `vmm/crates/services/luz-hal-host/data/NOTICE.cuttlefish` |

## Build and test tools that are not distributed

`protoc` 21.12 (BSD-3-Clause), Android build helpers inside WSL (`lpmake`, `avbtool`, `fec`, `signapk`: Apache-2.0;
`fsck.erofs` of erofs-utils: Apache-2.0 OR GPL-2.0-or-later), `r8` / D8 8.13.25 (BSD-3-Clause), `aapt2`, `apksig`
(Apache-2.0), a test APK of Termux (GPL-3.0; used only in tests, never shipped), the Google apps test package (never
distributed, ADR 0009), `cargo-deny`, `cargo-nextest`, `cargo-llvm-cov`.

## Regenerating the Rust and npm lists

The programs of a release carry `THIRD-PARTY-NOTICES.txt`, written by `tools/release/third_party_notices.py` from the
lock files (the installer build runs it). The lists below are for a review by hand:

- Rust: `cargo deny --manifest-path <Cargo.toml> list -f json -l crate` in `vmm/`, `apps/manager/src-tauri`,
  `rom/packages/luzarix-agent/agentd`, `rom/packages/luzarix-binfmt`; for crosvm in its own checkout.
- npm: the `license` field of every non-`dev` entry of `apps/manager/package-lock.json` (resolved in `node_modules`).
