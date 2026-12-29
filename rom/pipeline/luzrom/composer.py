# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A composer whose frame signal rests while nothing is drawn (ADR 0054).

The image's composer is the service of the vendor APEX `com.android.hardware.graphics.composer.ranchu`. The board gives it
`libluzh.so` (`rom/packages/luzarix-composer`) before the libraries whose functions it stands in for: a copy of the
service names it in the place of `libbase.so`, which the library brings along. The two names have the same length, so only
the string changes. Both files go to /vendor, and `luzarix-composer.rc` lays them over the APEX's folders.

The service is refused when it is another one than this recipe was read from: it must need `libbase.so` once, before
`libbinder_ndk.so` and `libc++.so`, and sleep with the function the library replaces.
"""

from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import zipfile
from pathlib import Path

from luzrom import camera, overlay, video

APEX = "com.android.hardware.graphics.composer.ranchu"
SERVICE = "android.hardware.graphics.composer3-service.ranchu"
REPLACED, OWN = "libbase.so", "libluzh.so"
AFTER = ("libbinder_ndk.so", "libc++.so")
SLEEP = "_ZNSt3__111this_thread9sleep_forERKNS_6chrono8durationIxNS_5ratioILl1ELl1000000000EEEEE"
DEFINE = "AIBinder_Class_define"
STAMP = "composer.json"
RC = "luzarix-composer.rc"
LIBRARIES, PROGRAMS = "lib64/luzarix-composer", "bin/luzarix-composer"
PACKAGE = Path(__file__).resolve().parents[2] / "packages" / "luzarix-composer"


def catalog(folder: Path) -> dict:
    """The stamp of `build_composer.sh`, checked against its library."""
    stamp = json.loads((folder / STAMP).read_text(encoding="utf-8"))
    library = folder / OWN
    if stamp.get("file") != OWN or not library.is_file():
        raise ValueError(f"composer library {folder}: no {OWN}")
    actual = hashlib.sha256(library.read_bytes()).hexdigest()
    if actual != stamp.get("sha256"):
        raise ValueError(f"composer library {folder}: sha256 {actual}, the stamp says {stamp.get('sha256')}")
    return {key: stamp[key] for key in ("sha256", "size_bytes", "android_api")}


def patch(service: bytes, needed: list[str], own: bytes) -> bytes:
    """The service that loads `libluzh.so` first; `needed` are the libraries it names, in their order."""
    name = b"\0" + REPLACED.encode() + b"\0"
    if service.count(name) != 1 or needed.count(REPLACED) != 1:
        raise ValueError(f"{SERVICE} does not name {REPLACED} once")
    late = [library for library in AFTER if library not in needed[needed.index(REPLACED):]]
    if late:
        raise ValueError(f"{SERVICE} does not load {late} after {REPLACED}")
    given = {symbol for symbol, defined in camera.symbols(own).items() if defined}
    if camera.symbols(service).get(SLEEP) is not False or not {SLEEP, DEFINE} <= given:
        raise ValueError(f"{SERVICE} does not sleep with the function of {OWN}")
    return service.replace(name, b"\0" + OWN.encode() + b"\0")


def extract(vendor_image: Path, work: Path) -> Path:
    """The service out of the vendor partition's APEX (WSL, root)."""
    point, payload, target = work / "mnt-vendor-composer", work / "composer_apex_payload.img", work / SERVICE
    point.mkdir(parents=True, exist_ok=True)
    subprocess.run(["mount", "-t", "erofs", "-o", "loop,ro", str(vendor_image), str(point)], check=True)
    try:
        with zipfile.ZipFile(point / "apex" / f"{APEX}.apex") as apex, apex.open("apex_payload.img") as src, \
                payload.open("wb") as dst:
            shutil.copyfileobj(src, dst)
    finally:
        subprocess.run(["umount", str(point)], check=True)
    subprocess.run(["debugfs", "-R", f"dump /bin/hw/{SERVICE} {target}", str(payload)], check=True, capture_output=True)
    if not target.is_file() or target.stat().st_size == 0:
        raise RuntimeError(f"bin/hw/{SERVICE} not found in the {APEX} payload")
    payload.unlink()
    return target


def prepare(vendor_image: Path, folder: Path, work: Path) -> Path:
    """The tree that goes into the vendor partition."""
    catalog(folder)
    service, tree = extract(vendor_image, work).read_bytes(), work / "composer-tree"
    own = (folder / OWN).read_bytes()
    for directory in (tree / LIBRARIES, tree / PROGRAMS, tree / "etc" / "init"):
        directory.mkdir(parents=True, exist_ok=True)
    (tree / PROGRAMS / SERVICE).write_bytes(patch(service, video.needed(service), own))
    (tree / LIBRARIES / OWN).write_bytes(own)
    shutil.copyfile(PACKAGE / RC, tree / "etc" / "init" / RC)
    return tree


def add(tree: Path, prepared: Path) -> list[str]:
    """Copies the prepared files into the vendor partition's tree; returns the added paths."""
    return [path for top in ("bin", "lib64", "etc") for path in overlay.add_tree(prepared, tree, top)]
