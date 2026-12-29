# Runtime pack

What runs a device next to our own programs (ADR 0027): crosvm with the Luzarix patches (`../crosvm`), gfxstream
(`../gfxstream`), `luz-net` (`../netstack`), SwiftShader, libslirp and r8Brain, in one folder with a `pack.json`
([`docs/packs.md`](../../docs/packs.md)). The runtime itself is `luzvm` (`vmm/bins/luzvm`), which comes with the programs, not
with the pack.

## `tools/build_pack.py`

Puts the pack together from the outputs of the recipes; `--help` lists its arguments.

- Every imported DLL must be in the pack, in Windows, or one of the three of the Visual C++ runtime, which is a
  prerequisite of the system and not part of the pack (ADR 0026; `luzctl host check` reports it).
- A debug C runtime fails the build (`--allow-debug-runtime` for development packs only: the `r8Brain.dll` that crosvm
  downloads is a debug build — pass the release one from `../r8brain` with `--r8brain`).
- Every component ships its licence text in `third-party/<component>/` (`--crosvm-source`, `--gfxstream-source`, the
  `LICENSE` of `--r8brain`; SwiftShader and libslirp bring theirs). A pack without one fails the build
  (`--allow-missing-licenses` for development packs only).

Tests: `tests/runtime`.

## `tools/build_operators.py`

Makes the catalog of mobile operators of the modem simulator (`operators.json` of `luz-signals`) from a pinned public list.

## `local.json`

Not tracked: which pack and image a development checkout uses on this computer
([`docs/building.md`](../../docs/building.md)).
