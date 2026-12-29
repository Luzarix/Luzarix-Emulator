# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Output of the libslirp recipe (build.ps1): the DLLs `slirp-0.dll` loads, `libslirp.lib` for crosvm, the licence
texts, the exact source archives that were built, and `libslirp.json`.

    python collect.py --project <work>/project --stage <work>/stage --build <work>/build --out <folder>
        --tools <work>/requirements.txt
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "runtime" / "tools"))
from build_pack import imports  # noqa: E402

# DLL name prefix → component: its licence, the licence files of its source folder, the source archives.
COMPONENTS = {
    "slirp": {"name": "libslirp", "spdx": "BSD-3-Clause", "folder": "libslirp", "licenses": ["COPYRIGHT", "LICENSE"]},
    # GLib links PCRE2 statically (its meson.build asks for a static pcre2 subproject).
    "glib": {"name": "GLib", "spdx": "LGPL-2.1-or-later", "folder": "glib-*",
             "licenses": ["LICENSES/LGPL-2.1-or-later.txt"], "archives": ["glib-*.tar.xz"], "embeds": ["pcre2"]},
    "pcre2": {"name": "PCRE2", "spdx": "BSD-3-Clause WITH PCRE2-exception", "folder": "pcre2-*",
              "licenses": ["LICENCE.md"], "archives": ["pcre2-*.tar.bz2", "pcre2_*_patch.zip"]},
    "intl": {"name": "proxy-libintl", "spdx": "LGPL-2.0-or-later", "folder": "proxy-libintl-*",
             "licenses": ["COPYING"], "archives": ["proxy-libintl-*.tar.gz"]},
}


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def component(dll: str) -> str:
    for prefix in COMPONENTS:
        if dll.lower().startswith(prefix):
            return prefix
    raise SystemExit(f"{dll}: no component known for it (add it to COMPONENTS with its licence)")


def closure(bin_dir: Path, root: str) -> list[Path]:
    """`root` and every DLL of `bin_dir` it loads, directly or not."""
    present = {path.name.lower(): path for path in bin_dir.glob("*.dll")}
    found, todo = {}, [present[root.lower()]]
    while todo:
        path = todo.pop()
        if path.name.lower() in found:
            continue
        found[path.name.lower()] = path
        todo += [present[name.lower()] for name in imports(path) if name.lower() in present]
    return sorted(found.values())


def main() -> int:
    parser = argparse.ArgumentParser()
    for name in ("project", "stage", "build", "out", "tools"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    subprojects = args.project / "subprojects"
    bin_dir = args.stage / "bin"
    roots = sorted(bin_dir.glob("slirp*.dll"))
    if len(roots) != 1:
        raise SystemExit(f"expected one slirp DLL in {bin_dir}, found {[p.name for p in roots]}")
    dlls = closure(bin_dir, roots[0].name)

    args.out.mkdir(parents=True, exist_ok=True)
    for path in dlls:
        shutil.copy2(path, args.out / path.name)
    # crosvm links `libslirp` (libslirp-sys); the import library names the DLL it was built with.
    shutil.copy2(args.stage / "lib" / "slirp.lib", args.out / "libslirp.lib")

    carriers = {component(path.name): [path.name] for path in dlls}
    for key in list(carriers):
        for embedded in COMPONENTS[key].get("embeds", []):
            carriers.setdefault(embedded, []).extend(carriers[key])
    used = sorted(carriers)
    licenses, sources = [], args.out / "sources"
    sources.mkdir(exist_ok=True)
    cache = subprojects / "packagecache"
    for key in used:
        info = COMPONENTS[key]
        folders = sorted(p for p in subprojects.glob(info["folder"]) if p.is_dir())
        if len(folders) != 1:
            raise SystemExit(f"{info['name']}: expected one source folder {info['folder']}, found {folders}")
        target = args.out / "licenses" / info["name"]
        target.mkdir(parents=True, exist_ok=True)
        for name in info["licenses"]:
            shutil.copy2(folders[0] / name, target / Path(name).name)
        for pattern in info.get("archives", []):
            for archive in cache.glob(pattern):
                shutil.copy2(archive, sources / archive.name)
        licenses.append({"spdx": info["spdx"], "components": [info["name"]], "dlls": carriers[key]})

    # libslirp comes from git at the pinned commit: its source archive is made from that checkout.
    slirp = subprojects / "libslirp"
    commit = subprocess.run(["git", "-C", str(slirp), "rev-parse", "HEAD"], capture_output=True, text=True,
                            check=True).stdout.strip()
    wrap = (subprojects / "libslirp.wrap").read_text(encoding="utf-8")
    pinned = re.search(r"^revision\s*=\s*(\S+)", wrap, re.MULTILINE).group(1)
    if commit != pinned:
        raise SystemExit(f"libslirp checkout at {commit}, the wrap pins {pinned}")
    archive = sources / f"libslirp-{commit[:12]}.tar.gz"
    subprocess.run(["git", "-C", str(slirp), "archive", "--format=tar.gz", f"--prefix=libslirp-{commit[:12]}/",
                    "-o", str(archive), "HEAD"], check=True)

    log = (args.build / "meson-logs" / "meson-log.txt").read_text(encoding="utf-8", errors="replace")
    compiler = re.search(r"C compiler for the host machine: (.+)", log)
    glib_wrap = (subprojects / "glib.wrap").read_text(encoding="utf-8")
    stamp = {
        "libslirp": {"commit": commit, "url": re.search(r"^url\s*=\s*(\S+)", wrap, re.MULTILINE).group(1)},
        "glib": {"source": re.search(r"^source_filename\s*=\s*(\S+)", glib_wrap, re.MULTILINE).group(1),
                 "sha256": re.search(r"^source_hash\s*=\s*(\S+)", glib_wrap, re.MULTILINE).group(1)},
        "compiler": compiler.group(1).strip() if compiler else None,
        "tools": [line.split()[0] for line in args.tools.read_text(encoding="utf-8").splitlines() if line.strip()],
        "files": [{"name": p.name, "sha256": sha256(p)} for p in sorted(args.out.glob("*.*")) if p.is_file()],
        "sources": [{"name": p.name, "sha256": sha256(p)} for p in sorted(sources.iterdir())],
        "licenses": licenses,
    }
    (args.out / "libslirp.json").write_text(json.dumps(stamp, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"dlls": [p.name for p in dlls], "licenses": [l["spdx"] for l in licenses]}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
