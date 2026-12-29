# Host libraries and services

- Build scripts of host graphics libraries: gfxstream, ANGLE, KosmicKrisp / MoltenVK (stage B6, phase C).
- Recipes of the third-party binaries of the runtime pack (ADR 0019): `crosvm` (patches), `gfxstream`, `libslirp`
  (with GLib as separate DLLs), `r8brain`, `swiftshader`; `runtime/tools/build_pack.py` puts them together.
- Ports of Cuttlefish host services when they are not reimplemented in `vmm/crates/services/luz-hal-host`.

Every upstream source is pinned by version or commit.
