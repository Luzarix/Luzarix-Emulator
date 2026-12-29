# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The codec service that has videos decoded by the host (stage B6, ADR 0041).

The service of `rom/packages/luzarix-video` runs on Android's own Codec2 libraries. A vendor program may not use those of the
software codec module (system APEX `com.android.media.swcodec`), so the vendor partition gets copies beside it: the
libraries the service needs and everything they need that is not open to vendor programs anyway (LL-NDK). They must be the
very ones the service was built against, which its stamp names; for another Android build it is built again.
"""

from __future__ import annotations

import hashlib
import json
import shutil
import struct
import subprocess
import zipfile
from pathlib import Path

from luzrom import overlay

APEX = "com.android.media.swcodec"
SERVICE = "android.hardware.media.c2-default-service"        # the name the image's own policy has a domain for
STAMP = "video.json"
LIBRARIES = "lib64/luzarix-video"
# What the service calls itself.
ROOTS = ("libcodec2_aidl_V2.so", "libcodec2_vndk.so", "libcodec2.so", "libcodec2_soft_common.so", "libutils.so", "libc++.so",
         "android.hardware.media.c2-V2-ndk.so")
BINDER = "libbinder_ndk.so"                                   # LL-NDK, but the NDK's own copy lacks what services call
FILES = {"luzarix-video.rc": "etc/init", "luzarix-video.vintf.xml": "etc/vintf/manifest", "media_codecs_c2.xml": "etc"}
PACKAGE = Path(__file__).resolve().parents[2] / "packages" / "luzarix-video"


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def catalog(folder: Path) -> dict:
    """The stamp of `build_video.sh`, checked against its program."""
    stamp = json.loads((folder / STAMP).read_text(encoding="utf-8"))
    program = folder / SERVICE
    if stamp.get("file") != SERVICE or not program.is_file():
        raise ValueError(f"codec service {folder}: no {SERVICE}")
    if _sha256(program) != stamp.get("sha256"):
        raise ValueError(f"codec service {folder}: sha256 {_sha256(program)}, the stamp says {stamp.get('sha256')}")
    if not stamp.get("libraries"):
        raise ValueError(f"codec service {folder}: the stamp names no libraries")
    return {key: stamp[key] for key in ("sha256", "size_bytes", "android_api", "libraries")}


def needed(data: bytes) -> list[str]:
    """The libraries a 64-bit ELF asks the loader for."""
    if data[:5] != b"\x7fELF\x02":
        raise ValueError("not a 64-bit ELF")
    offset, = struct.unpack_from("<Q", data, 0x28)
    size, count = struct.unpack_from("<HH", data, 0x3A)
    sections = [struct.unpack_from("<IIQQQQIIQQ", data, offset + index * size) for index in range(count)]
    dynamic = next((section for section in sections if section[1] == 6), None)         # SHT_DYNAMIC
    if dynamic is None:
        raise ValueError("no dynamic section")
    strings, found = sections[dynamic[6]][4], []
    for position in range(dynamic[4], dynamic[4] + dynamic[5], 16):
        tag, value = struct.unpack_from("<QQ", data, position)
        if tag == 1:                                                                    # DT_NEEDED
            start = strings + value
            found.append(data[start:data.index(b"\0", start)].decode())
    return found


def closure(module: Path, open_to_vendor: set[str]) -> list[str]:
    """The files of `module` the service needs, with everything they need themselves."""
    found: list[str] = []
    waiting = list(ROOTS)
    while waiting:
        name = waiting.pop(0)
        if name in found or name in open_to_vendor:
            continue
        if not (module / name).is_file():
            raise ValueError(f"the codec service needs {name}, which neither {APEX} nor the LL-NDK has")
        found.append(name)
        waiting += needed((module / name).read_bytes())
    return sorted(found)


def extract(system_image: Path, work: Path) -> Path:
    """The libraries for the service out of the system partition (WSL, root): `inside` the ones to copy, `outside` the
    system's own that it is linked with."""
    point, payload, out = work / "mnt-system-video", work / "video_apex_payload.img", work / "video"
    for folder in (point, out / "module", out / "inside", out / "outside"):
        folder.mkdir(parents=True, exist_ok=True)
    subprocess.run(["mount", "-t", "erofs", "-o", "loop,ro", str(system_image), str(point)], check=True)
    try:
        system = point / "system"
        packed = next((path for path in sorted((system / "apex").glob(f"{APEX}*"))), None)
        if packed is None:
            raise ValueError(f"the system partition has no {APEX}")
        _payload(packed, payload, work)
        open_to_vendor = set((system / "etc" / "llndk.libraries.txt").read_text(encoding="utf-8").split())
        shutil.copyfile(system / "lib64" / BINDER, out / "outside" / BINDER)
    finally:
        subprocess.run(["umount", str(point)], check=True)
    subprocess.run(["debugfs", "-R", f"rdump /lib64 {out / 'module'}", str(payload)], check=True, capture_output=True)
    payload.unlink()
    module = out / "module" / "lib64"
    for name in closure(module, open_to_vendor):
        shutil.copyfile(module / name, out / "inside" / name)
    shutil.rmtree(out / "module")
    return out


def _payload(packed: Path, target: Path, work: Path) -> None:
    """The file system image in an APEX, which may be compressed: then the APEX itself is the member `original_apex`."""
    with zipfile.ZipFile(packed) as apex:
        if "original_apex" in apex.namelist():
            inner = work / "video_original.apex"
            with apex.open("original_apex") as source, inner.open("wb") as out:
                shutil.copyfileobj(source, out)
            _payload(inner, target, work)
            inner.unlink()
            return
        with apex.open("apex_payload.img") as source, target.open("wb") as out:
            shutil.copyfileobj(source, out)


def prepare(system_image: Path, folder: Path, work: Path) -> Path:
    """The tree that goes into the vendor partition."""
    wanted, found = catalog(folder)["libraries"], extract(system_image, work) / "inside"
    actual = {path.name: _sha256(path) for path in found.iterdir()}
    if actual != wanted:
        other = sorted(name for name in actual.keys() | wanted.keys() if actual.get(name) != wanted.get(name))
        raise ValueError(f"codec service {folder}: built against other libraries than this image has: {', '.join(other)}")
    tree = work / "video-tree"
    for name in ("bin/hw", LIBRARIES, *FILES.values()):
        (tree / name).mkdir(parents=True, exist_ok=True)
    shutil.copyfile(folder / SERVICE, tree / "bin" / "hw" / SERVICE)
    for path in found.iterdir():
        shutil.copyfile(path, tree / LIBRARIES / path.name)
    for name, target in FILES.items():
        shutil.copyfile(PACKAGE / name, tree / target / name.replace(".vintf.", "."))
    return tree


def add(tree: Path, prepared: Path) -> list[str]:
    """Copies the prepared files into the vendor partition's tree; returns the added paths."""
    return [path for top in ("bin", "lib64", "etc") for path in overlay.add_tree(prepared, tree, top)]
