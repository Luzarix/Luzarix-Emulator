# r8brain — release build of `r8Brain.dll`

crosvm's Windows audio device (`win_audio`) resamples with [r8brain-free-src](https://github.com/avaneev/r8brain-free-src)
(MIT) through four C functions (`r8b_create`, `r8b_delete`, `r8b_clear`, `r8b_process`). The prebuilt `r8Brain.dll`
that crosvm's build downloads is a **debug** build: it imports `ucrtbased.dll` and `vcruntime140d.dll`, which may not be
redistributed. The runtime pack therefore carries a release build made here.

- Source: r8brain-free-src tag `version-6.5`, commit `3c930bf6825c0cfea4a813210c83b1a650c820b5` (pinned in
  `build.ps1`); no patches. Wrapper: its own `DLL/r8bsrc.cpp` + `r8bbase.cpp`, no IPP / PFFFT.
- Build: `./build.ps1 -Source <checkout folder> -Out <output folder>` (MSVC `cl /O2 /MD`; needs Visual Studio C++ build
  tools). Output: `r8Brain.dll`, `r8Brain.lib`, `LICENSE`.
- Compatibility: the DLL exports the functions crosvm's `r8brain_sys` binds (and `r8b_inlen`, unused); crosvm.exe is not
  rebuilt — the pack builder takes `r8Brain.dll` from `--r8brain` instead of next to crosvm.
- Imports: `KERNEL32`, `VCRUNTIME140`, `VCRUNTIME140_1`, `api-ms-win-crt-*` — the Visual C++ runtime that the system
  provides as a prerequisite (ADR 0026); no debug runtime.
