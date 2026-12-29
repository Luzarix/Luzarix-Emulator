# libslirp — the user-mode network of crosvm on Windows

crosvm's network device on Windows (`net_util`, feature `slirp`) runs [libslirp](https://gitlab.freedesktop.org/slirp/libslirp)
in its `run-slirp` process and links it through the import library `libslirp.lib`. The prebuilt that crosvm's build
downloads links GLib, gettext's libintl and libiconv statically (MSYS2 packages of unknown revisions, ADR 0019); the
runtime pack takes this build instead.

- Sources, pinned: libslirp tag `v4.9.8` (commit in `subprojects/libslirp.wrap`, BSD-3-Clause); GLib `2.90.3`
  (`subprojects/glib.wrap`, release archive by SHA-256, LGPL-2.1-or-later) with the subprojects its own wraps pin by
  SHA-256: PCRE2 10.46 (linked into GLib statically, BSD-3-Clause WITH PCRE2-exception) and proxy-libintl 0.5
  (LGPL-2.0-or-later; it loads a real `intl.dll` only if one is present). GLib's other libraries (gobject, gio, with
  libffi and zlib) are built but not shipped: libslirp needs `glib-2.0` alone.
- Tools: MSVC of the Visual Studio build tools (GLib's own Windows toolchain), meson 1.12.1 and ninja 1.13.2 from PyPI
  pinned by wheel hash, in a venv of the work folder.
- `meson.build` is a wrapper project: GLib, then libslirp, every library shared (`-Ddefault_library=shared`), the
  release C runtime (`/MD`). libslirp asks for an `iconv` dependency on Windows that only a static GLib needs; the
  wrapper supplies an empty one (GLib carries win_iconv).
- Build: `./build.ps1 -Work <folder> -Out <folder>` (needs network for the downloads; ~3 min). `collect.py` takes the
  DLLs `slirp-0.dll` loads (by its import table), `libslirp.lib` for crosvm, the licence texts and the exact source
  archives that were built, and writes `libslirp.json` (commit, GLib archive hash, compiler, tools, files and sources
  by SHA-256, licences with the DLLs that carry them).

## Output

| File | What |
|---|---|
| `slirp-0.dll` | libslirp; imports `glib-2.0-0.dll`, ws2_32, iphlpapi and the C runtime |
| `glib-2.0-0.dll` | GLib with PCRE2 inside; imports `intl-8.dll` |
| `intl-8.dll` | proxy-libintl |
| `libslirp.lib` | import library of `slirp-0.dll` for crosvm (`libslirp-sys` links `libslirp`) |
| `licenses/<component>/` | licence texts, copied into the pack as `third-party/libslirp/` |
| `sources/` | the archives that were built — published with a release pack at its `sources_url` (LGPL-2.1 section 6) |
| `libslirp.json` | the stamp `build_pack.py --libslirp` checks |

File names inside the DLLs are relative (`/d1trimfile`), and GLib keeps a neutral install prefix: no folder of the
building computer.

## Use

- crosvm: patch `host/crosvm/patches/0013` — with `LUZ_LIBSLIRP_DIR=<output>` the build links that `libslirp.lib`
  and downloads nothing; crosvm.exe then imports `slirp-0.dll`.
- Runtime pack: `build_pack.py --libslirp <output>` copies the DLLs and licence texts and names the licences in
  `pack.json` (LGPL entries with `sources_url`).
