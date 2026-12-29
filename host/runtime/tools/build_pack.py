# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds the runtime pack of Windows x86_64 (`docs/packs.md`, ADR 0018): one folder with everything a device needs
on the host, and its `pack.json`.

    python host/runtime/tools/build_pack.py --crosvm <crosvm.exe> --gfxstream <gfxstream_backend.dll>
        --swiftshader <folder with vk_swiftshader.dll and vk_swiftshader_icd.json>
        --r8brain <folder with the release r8Brain.dll and its LICENSE> --libslirp <output of host/libslirp/build.ps1>
        --crosvm-source <crosvm checkout> --gfxstream-source <gfxstream checkout>
        --out <folder> --version 0.2.0 --base-url https://downloads.example/emulator

- crosvm and libslirp (`--libslirp`: the build of `host/libslirp`, GLib and proxy-libintl as separate DLLs, their
  licence texts in `third-party/libslirp/`; without it the prebuilt next to crosvm), r8Brain (`host/r8brain`),
  `gfxstream_backend.dll` and SwiftShader in `lib64/vulkan/` (the `host-cpu` mode).
- The Visual C++ runtime is not part of the pack: it is a prerequisite of the system (ADR 0026), installed by
  Microsoft's own Visual C++ Redistributable. `SYSTEM_PREREQUISITES` names the DLLs the pack's files may import from it
  (the same three that `host.check` reports as the `vc_runtime` row); any other import must be in the pack or in Windows.
  A debug C runtime (`ucrtbased.dll`, `*140d.dll`) is not redistributable and fails the build unless
  `--allow-debug-runtime` (development packs only).
- Every component of the pack ships its licence text in `third-party/<component>/`: crosvm and gfxstream (with the
  licences of the header-only parts it is built with) from their checkouts, r8brain from its build folder, SwiftShader
  and libslirp from their recipes' outputs. A pack without one of them fails the build unless
  `--allow-missing-licenses` (development packs only).
- Every third-party binary must come from a recipe of this repository at a pinned source (ADR 0019): crosvm's MSYS2
  prebuilt of libslirp and a SwiftShader without the stamp of its recipe fail the build unless `--allow-spike-inputs`
  (development packs only).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import struct
import sys
from pathlib import Path
from typing import Dict, Iterable, List

PACK_FORMAT = "1.3"
# `runtime.features` and the text that only a crosvm with the feature carries (a variable its patch reads).
CROSVM_FEATURES = {"memory_return": b"LUZ_GUEST_BLOCKS", "host_sound": b"LUZ_SOUND",
                   "input_from_file": b"takes its events from a pipe",
                   "snapshots": b"the time of the VM did not stop"}      # a message of patch 0021
CROSVM_LIBRARIES = ("libslirp-0.dll",)
R8BRAIN = "r8Brain.dll"                        # next to crosvm = the debug prebuilt; `--r8brain` = host/r8brain build
# The Visual C++ runtime (x64) of the system (ADR 0026): imports of these DLLs need nothing in the pack. The host check
# (`luz-server`, `methods/host/vc_runtime.rs`) reports exactly these files; extend both together.
SYSTEM_PREREQUISITES = ("msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll")
SWIFTSHADER = ("vk_swiftshader.dll", "vk_swiftshader_icd.json")
DEBUG_RUNTIME = ("ucrtbased.dll", "vcruntime140d.dll", "vcruntime140_1d.dll", "msvcp140d.dll")
MSYS2_MARK = b"Built by MSYS2 project"          # in crosvm's prebuilt libslirp (GCC of MSYS2, GLib linked in)
SWIFTSHADER_STAMP = "swiftshader.json"          # written by the SwiftShader recipe: its pinned commit
LIBSLIRP_STAMP = "libslirp.json"                # written by the libslirp recipe: sources, files, licences
NETSTACK_STAMP = "luz-net.json"                 # written by host/netstack/build.py: Go, modules, licences (ADR 0024)
NETSTACK = "luz-net.exe"
LICENSES = [
    {"spdx": "BSD-3-Clause", "components": ["crosvm with the Luzarix patches"]},
    {"spdx": "Apache-2.0 OR MIT", "components": ["gfxstream (host backend) with the Luzarix patch"]},
    {"spdx": "Apache-2.0", "components": ["SwiftShader"]},
    {"spdx": "MIT", "components": ["r8brain-free-src"]},
]
# What host/swiftshader links into vk_swiftshader.dll besides SwiftShader itself (its README).
SWIFTSHADER_PARTS_LICENSES = [
    {"spdx": "Apache-2.0 WITH LLVM-exception", "components": ["LLVM 10 (SwiftShader's JIT)"]},
    {"spdx": "Apache-2.0", "components": ["marl", "SPIRV-Tools", "astc-encoder (in SwiftShader)"]},
    {"spdx": "MIT", "components": ["SPIRV-Headers (in SwiftShader)"]},
]
# The licence texts of gfxstream's header-only parts (`third_party/<name>/LICENSE` of its checkout).
GFXSTREAM_PARTS = ("vulkan", "stb", "renderdoc", "opengl", "glm", "drm", "x11", "xcb")
# Which folder of `third-party/` holds the licence of a file of the pack.
LICENSE_FOLDERS = {"crosvm.exe": "crosvm", "gfxstream_backend.dll": "gfxstream", "r8Brain.dll": "r8brain",
                   "vk_swiftshader.dll": "swiftshader", "slirp-0.dll": "libslirp", "libslirp-0.dll": "libslirp",
                   "luz-net.exe": "luz-net"}
# crosvm's prebuilt libslirp (development packs): GLib, libintl and libiconv linked in.
PREBUILT_SLIRP_LICENSES = [
    {"spdx": "BSD-3-Clause", "components": ["libslirp"]},
    {"spdx": "LGPL-2.1-or-later", "components": ["GLib, GNU libintl, GNU libiconv (used by libslirp)"]},
]


def imports(path: Path) -> List[str]:
    """Names of the DLLs a PE file imports (its import directory)."""
    data = path.read_bytes()
    header = struct.unpack_from("<I", data, 0x3C)[0]
    sections, optional_size = struct.unpack_from("<H", data, header + 6)[0], struct.unpack_from("<H", data, header + 20)[0]
    optional = header + 24
    directories = optional + (112 if struct.unpack_from("<H", data, optional)[0] == 0x20B else 96)
    rva = struct.unpack_from("<I", data, directories + 8)[0]
    table = []
    for index in range(sections):
        at = optional + optional_size + index * 40
        size, address, _, raw = struct.unpack_from("<IIII", data, at + 8)
        table.append((address, max(size, 1), raw))

    def offset(value: int) -> int:
        for address, size, raw in table:
            if address <= value < address + size:
                return value - address + raw
        raise ValueError(f"{path.name}: address {value:#x} outside its sections")
    names, at = [], offset(rva) if rva else None
    while at is not None:
        entry = struct.unpack_from("<5I", data, at)
        if entry[3] == 0:
            break
        start = offset(entry[3])
        names.append(data[start:data.index(b"\0", start)].decode("ascii"))
        at += 20
    return names


def problems(folder: Path, allow_debug: bool, system: Path = Path("C:/Windows/System32")) -> List[str]:
    """Imports that the pack does not carry and the system does not provide (Windows, or the Visual C++ runtime that
    is a prerequisite, ADR 0026); debug runtimes."""
    carried = {path.name.lower() for path in folder.rglob("*.dll")}
    found = []
    for binary in sorted([*folder.rglob("*.exe"), *folder.rglob("*.dll")]):
        for name in imports(binary):
            lower = name.lower()
            if lower in DEBUG_RUNTIME:
                if not allow_debug:
                    found.append(f"{binary.name} needs the debug runtime {name} (not redistributable)")
            elif lower not in carried and not lower.startswith(("api-ms-win-", "ext-ms-")) \
                    and lower not in SYSTEM_PREREQUISITES and not (system / name).exists():
                found.append(f"{binary.name} needs {name}, which is neither in the pack nor in Windows")
    return found


def spike_inputs(folder: Path) -> List[str]:
    """Third-party binaries that no recipe of this repository built (ADR 0019)."""
    found = []
    slirp = folder / CROSVM_LIBRARIES[0]
    if slirp.is_file() and MSYS2_MARK in slirp.read_bytes():
        found.append(f"{slirp.name} is crosvm's MSYS2 prebuilt: GLib, libintl and libiconv linked in from packages "
                     "whose exact source is unknown")
    vulkan = folder / "lib64" / "vulkan"
    if (vulkan / SWIFTSHADER[0]).is_file():
        if not (vulkan / SWIFTSHADER_STAMP).is_file():
            found.append(f"{SWIFTSHADER[0]} is a prebuilt (no {SWIFTSHADER_STAMP} of the SwiftShader recipe)")
        else:
            stamp = json.loads((vulkan / SWIFTSHADER_STAMP).read_text(encoding="utf-8-sig"))
            named = {entry["name"]: entry["sha256"] for entry in stamp.get("files", [])}
            found += [f"{name} is not the file its {SWIFTSHADER_STAMP} names" for name in SWIFTSHADER
                      if named.get(name) != sha256(vulkan / name)]
    return found


def missing_licenses(folder: Path) -> List[str]:
    """Components of the pack with no licence text in `third-party/`."""
    found = set()
    for name, part in LICENSE_FOLDERS.items():
        present = any(path.name.lower() == name.lower() for path in folder.rglob(name))
        if present and not any(path.is_file() for path in (folder / "third-party" / part).rglob("*")):
            found.add(f"{name}: no licence text in third-party/{part}/")
    return sorted(found)


def copy_licenses(args, out: Path) -> None:
    """The licence texts of crosvm, gfxstream and r8brain (the others come with their recipes' outputs)."""
    third_party = out / "third-party"

    def take(source: Path, target: str) -> None:
        if not source.is_file():
            raise SystemExit(f"missing licence text: {source}")
        (third_party / target).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, third_party / target)
    if args.crosvm_source:
        take(args.crosvm_source / "LICENSE", "crosvm/LICENSE")
    if args.gfxstream_source:
        take(args.gfxstream_source / "LICENSE", "gfxstream/LICENSE")
        for part in GFXSTREAM_PARTS:
            take(args.gfxstream_source / "third_party" / part / "LICENSE", f"gfxstream/{part}/LICENSE")
    if args.r8brain:
        take(args.r8brain / "LICENSE", "r8brain/LICENSE")


def copy(files: Iterable[Path], target: Path) -> None:
    target.mkdir(parents=True, exist_ok=True)
    for path in files:
        if not path.is_file():
            raise SystemExit(f"missing: {path}")
        shutil.copy2(path, target / path.name)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def role(relative: str) -> str:
    name = relative.rsplit("/", 1)[-1].lower()
    if name == "crosvm.exe":
        return "luzvm"                         # the VM process of this runtime (packs.md)
    if name.endswith(".dll"):
        return "library"
    return "license" if relative.startswith("third-party/") else "other"


def libslirp(folder: Path) -> Dict:
    """The stamp of a `host/libslirp` build, its files checked against it."""
    stamp = json.loads((folder / LIBSLIRP_STAMP).read_text(encoding="utf-8"))
    for entry in stamp["files"]:
        if sha256(folder / entry["name"]) != entry["sha256"]:
            raise SystemExit(f"{folder / entry['name']}: not the file its {LIBSLIRP_STAMP} names")
    return stamp


def netstack(folder: Path) -> Dict:
    """The stamp of a `host/netstack/build.py` build, its binary checked against it."""
    stamp = json.loads((folder / NETSTACK_STAMP).read_text(encoding="utf-8"))
    for entry in stamp["files"]:
        if sha256(folder / entry["name"]) != entry["sha256"]:
            raise SystemExit(f"{folder / entry['name']}: not the file its {NETSTACK_STAMP} names")
    return stamp


def features(crosvm: Path) -> List[str]:
    """What this crosvm can do that an older one cannot, read from the program itself."""
    data = crosvm.read_bytes()
    return [name for name, mark in CROSVM_FEATURES.items() if mark in data]


def manifest(folder: Path, version: str, base_url: str, licenses: List[Dict]) -> Dict:
    files, root = [], f"{base_url.rstrip('/')}/runtime-windows-x86_64/{version}"   # sources of copyleft parts: root/sources/
    for path in sorted(p for p in folder.rglob("*") if p.is_file() and p.name != "pack.json"):
        relative = path.relative_to(folder).as_posix()
        files.append({"path": relative, "role": role(relative),
                      "url": f"{root}/{relative}",
                      "sha256": sha256(path), "size_bytes": path.stat().st_size})
    return {"luz_pack": PACK_FORMAT, "id": "runtime-windows-x86_64", "kind": "runtime", "version": version,
            "description": "Device runtime for Windows x86_64: crosvm, gfxstream, SwiftShader.",
            "platform": {"os": "windows", "arch": "x86_64"}, "lvb": {"major": 1, "minor_min": 0, "minor_max": 1},
            "runtime": {"features": features(folder / "crosvm.exe")},
            "files": files, "licenses": [dict(entry, sources_url=f"{root}/sources/") if "GPL" in entry["spdx"] else entry
                                         for entry in licenses]}


def main(argv: List[str]) -> int:
    parser = argparse.ArgumentParser(prog="build_pack.py", description=__doc__.split("\n\n")[0])
    parser.add_argument("--crosvm", type=Path, required=True)
    parser.add_argument("--gfxstream", type=Path, required=True)
    parser.add_argument("--swiftshader", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--r8brain", type=Path, help="folder with the release r8Brain.dll (host/r8brain/build.ps1); "
                        "default: the debug prebuilt next to crosvm")
    parser.add_argument("--libslirp", type=Path, help="output of host/libslirp/build.ps1 (ADR 0019); "
                        "default: crosvm's prebuilt next to crosvm")
    parser.add_argument("--netstack", type=Path, help="output of host/netstack/build.py: luz-net, the device's own "
                        "network stack (ADR 0024); without it devices keep libslirp and refuse a proxy")
    parser.add_argument("--crosvm-source", type=Path, help="crosvm checkout: its LICENSE goes into the pack")
    parser.add_argument("--gfxstream-source", type=Path, help="gfxstream checkout: its LICENSE and those of the "
                        "header-only parts it is built with go into the pack")
    parser.add_argument("--allow-missing-licenses", action="store_true",
                        help="development packs: accept a pack without the licence text of a component")
    parser.add_argument("--allow-debug-runtime", action="store_true")
    parser.add_argument("--allow-spike-inputs", action="store_true",
                        help="development packs: accept prebuilt third-party binaries (ADR 0019)")
    args = parser.parse_args(argv)
    if args.out.exists() and any(args.out.iterdir()):
        raise SystemExit(f"{args.out} is not empty")
    licenses = list(LICENSES)
    if args.libslirp:
        stamp = libslirp(args.libslirp)
        copy([args.libslirp / e["name"] for e in stamp["files"] if e["name"].lower().endswith(".dll")], args.out)
        shutil.copytree(args.libslirp / "licenses", args.out / "third-party" / "libslirp")
        licenses += [{"spdx": e["spdx"], "components": e["components"]} for e in stamp["licenses"]]
    else:
        copy([args.crosvm.parent / name for name in CROSVM_LIBRARIES], args.out)
        licenses += PREBUILT_SLIRP_LICENSES
    copy([args.crosvm, args.gfxstream, (args.r8brain or args.crosvm.parent) / R8BRAIN], args.out)
    if args.netstack:
        stamp = netstack(args.netstack)
        copy([args.netstack / NETSTACK], args.out)
        shutil.copytree(args.netstack / "licenses", args.out / "third-party" / "luz-net")
        spdx: Dict[str, List[str]] = {}
        for entry in stamp["licenses"]:
            spdx.setdefault(entry["spdx"], []).append(entry["module"])
        licenses += [{"spdx": key, "components": [f"luz-net: {', '.join(modules)}"]} for key, modules in spdx.items()]
    copy([args.swiftshader / name for name in (*SWIFTSHADER, SWIFTSHADER_STAMP)
          if name != SWIFTSHADER_STAMP or (args.swiftshader / name).is_file()], args.out / "lib64" / "vulkan")
    if (args.swiftshader / "licenses").is_dir():         # host/swiftshader: SwiftShader and the parts linked in
        shutil.copytree(args.swiftshader / "licenses", args.out / "third-party" / "swiftshader")
        licenses += SWIFTSHADER_PARTS_LICENSES
    copy_licenses(args, args.out)
    if args.allow_debug_runtime:
        copy([path for name in DEBUG_RUNTIME if (path := args.crosvm.parent / name).is_file()], args.out)
    found = problems(args.out, args.allow_debug_runtime)
    if not args.allow_spike_inputs:
        found += [f"{line} (development packs: --allow-spike-inputs)" for line in spike_inputs(args.out)]
    if not args.allow_missing_licenses:
        found += [f"{line} (development packs: --allow-missing-licenses)" for line in missing_licenses(args.out)]
    for line in found:
        print(f"error: {line}", file=sys.stderr)
    if found:
        return 1
    (args.out / "pack.json").write_text(json.dumps(manifest(args.out, args.version, args.base_url, licenses),
                                                   indent=2) + "\n", encoding="utf-8")
    print(f"{args.out}: {sum(1 for _ in args.out.rglob('*') if _.is_file())} files")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
