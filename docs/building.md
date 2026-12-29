# Building from source

What you need, where the build output goes, and the order of the parts. Windows 11 x86_64 is the only host today.

## Tools

| For | Tool |
|---|---|
| `luzd`, `luzctl`, `luzvm` (`vmm/`) | Rust through rustup: the version in `vmm/rust-toolchain.toml` is installed on first use; Visual Studio Build Tools (C++ workload, Windows SDK) |
| The Emulator Manager (`apps/manager/`) | the same Rust toolchain; Node 20+; WebView2 (part of Windows 11) |
| `luz-net` (`host/netstack/`) | Go 1.27 (`go.mod` pins the toolchain) |
| The runtime pack (`host/`) | the recipes of [`host/README.md`](../host/README.md): crosvm (Rust, protoc), gfxstream and SwiftShader (CMake, Ninja, LLVM `clang-cl`), libslirp (meson, ninja: pinned by the recipe), r8brain |
| The tools and tests | Python 3.12 (`ci/requirements.txt`) |
| Android images (`rom/`) | WSL2 with Ubuntu 24.04; Java 17+ and the Android build tools named in each package's build script |
| Checks | `ci/check.ps1` and the tools of [`ci/README.md`](../ci/README.md) |

## Where files go

- **The dev root** (ADR 0025): downloads, tools, build output of the recipes, reports and scratch files of the tools
  and spikes live outside the repository, in `LUZARIX_DEV_ROOT`, else the `dev_root` of `host/runtime/local.json`, else
  `~/LuzarixDev`. Python tools find it through `tools/devroot.py`; WSL scripts read `LUZARIX_DEV_ROOT` (a WSL path).
- **`host/runtime/local.json`** (not tracked) names what the runtime and the spikes use on this PC:
  ```json
  { "dev_root": "D:/work/luzarix-dev", "crosvm": "<runtime pack>/crosvm.exe",
    "image_dir": "<an image folder>", "device_root": "<dev root>/devices", "luzd": "<target>/debug/luzd.exe" }
  ```
- **Rust build output**: `target/` inside each workspace by default. Sources on a slow or FAT32 disk: set
  `CARGO_TARGET_DIR`, or give the workspace its own `.cargo/config.toml` (not tracked: `vmm/`,
  `apps/manager/src-tauri/`, `rom/packages/luzarix-agent/agentd/`, `rom/packages/luzarix-binfmt/`):
  ```toml
  [build]
  target-dir = "D:/work/cargo-target-vmm"
  ```
  The tracked `rom/packages/.cargo/config.toml` holds the linker settings of the static musl builds of the guest
  programs.
- **Never in the repository**: Android images, device disks, downloads, keys. Signing keys of your own builds go to
  `<dev root>/keys/` (the image pipeline and the APK builders read them there); official images are signed with the
  project's keys, which are not public.

## Order

```
cd vmm && cargo build --workspace                        # luzd, luzctl, luzvm
python host/netstack/build.py --out <folder>             # luz-net
# crosvm, gfxstream, SwiftShader, libslirp, r8brain: host/*/README.md
python host/runtime/tools/build_pack.py ...              # the runtime pack (docs/packs.md)
# an image: rom/README.md (WSL2)
cd apps/manager && npm install && npm run app:build      # the Manager's installer (below)
powershell -NoProfile -File ci/check.ps1                 # every check
```

## The Manager's installer

`npm run app:build` (in `apps/manager`, needs Python) runs `scripts/build_installer.py`: it builds `luzd`, `luzctl`
and `luzvm` in release, stages them in `<dev root>/staging/manager` and gives them to `tauri build`, so that they are
installed next to the Manager. The NSIS installer is per user (no administrator); it carries `LICENSE` and `NOTICE`.
When Microsoft's Visual C++ runtime (x64) is missing or too old, the installer and later the Manager offer to
download and run Microsoft's own installer (`src-tauri/nsis/hooks.nsh`, ADR 0026).

The build has its own Cargo output folder (`--target-dir`, default `<dev root>/cargo-target-dist`), passes
`--remap-path-prefix` and `/PDBALTPATH` so that the programs do not name folders of the building computer, warns
about any that are left, and prints the size and SHA-256 of the installer and of the programs.

`luzd` finds the runtime and images through its settings (`docs/api.md`, `settings.*`); in a checkout it falls back to
`host/runtime/local.json`.
