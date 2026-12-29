# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Cameras that show the host's picture (stage B4, ADR 0038).

The image's camera provider is Google's emulated camera HAL (vendor APEX `com.google.emulated.camera.provider.hal`). Its
library can play a video file as a camera: the camera's entry in the list `emu_camera_main.json` names `"source": "video"`
and a `"file_path"`, and everything the library does with that file goes through `libmediandk.so`. The board gives it

- a copy of the library that is linked to `libluzcamio.so` (`rom/packages/luzarix-camera`) instead: the same functions,
  the pictures of the host. The two names have the same length, so only the string changes;
- the list of cameras with that source for the back and the front one;
- the descriptions of these two with what the source cannot serve taken out (it would give apps empty pictures): raw
  sensor pictures, ten-bit video, depth, and the front camera's two imaginary parts.

They go to /vendor (labels of the vendor's own `file_contexts`), and `luzarix-camera.rc` lays them over the APEX's
folders. The library is refused when it is another one than the source below was read from: it must need `libmediandk.so`
once, and nothing of it that `libluzcamio.so` lacks.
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

APEX = "com.google.emulated.camera.provider.hal"
HAL = "libgooglecamerahwl_impl.so"
MEDIA, OWN = "libmediandk.so", "libluzcamio.so"
STAMP = "camera.json"
RC = "luzarix-camera.rc"
LIST = "emu_camera_main.json"
CAMERAS = {"back": "emu_camera_back.json", "front": "emu_camera_front.json"}
LIBRARIES, SETTINGS = "lib64/luzarix-camera", "etc/luzarix-camera"
FORMATS_NOT_SERVED = {"32", "37", "38", "54"}                  # RAW_SENSOR, RAW10, RAW12, YCBCR_P010
STREAM_LISTS = ("android.scaler.availableStreamConfigurations", "android.scaler.availableMinFrameDurations",
                "android.scaler.availableStallDurations")
NOT_SERVED = {"RAW", "LOGICAL_MULTI_CAMERA", "ULTRA_HIGH_RESOLUTION_SENSOR", "REMOSAIC_REPROCESSING",
              "DYNAMIC_RANGE_TEN_BIT", "COLOR_SPACE_PROFILES", "DEPTH_OUTPUT"}
KEYS_NOT_SERVED = ("android.logicalMultiCamera.", "android.depth.", "android.request.availableDynamicRangeProfilesMap",
                   "android.request.recommendedTenBitDynamicRangeProfile",
                   "android.request.availableColorSpaceProfilesMap")
LEVEL = "android.info.supportedHardwareLevel"
PACKAGE = Path(__file__).resolve().parents[2] / "packages" / "luzarix-camera"


def catalog(folder: Path) -> dict:
    """The stamp of `build_camera.sh`, checked against its library."""
    stamp = json.loads((folder / STAMP).read_text(encoding="utf-8"))
    library = folder / OWN
    if stamp.get("file") != OWN or not library.is_file():
        raise ValueError(f"camera library {folder}: no {OWN}")
    actual = hashlib.sha256(library.read_bytes()).hexdigest()
    if actual != stamp.get("sha256"):
        raise ValueError(f"camera library {folder}: sha256 {actual}, the stamp says {stamp.get('sha256')}")
    return {key: stamp[key] for key in ("sha256", "size_bytes", "android_api")}


def symbols(data: bytes) -> dict[str, bool]:
    """The names of a 64-bit ELF's dynamic symbols -> whether it defines them."""
    if data[:5] != b"\x7fELF\x02":
        raise ValueError("not a 64-bit ELF")
    offset, = struct.unpack_from("<Q", data, 0x28)
    size, count = struct.unpack_from("<HH", data, 0x3A)
    sections = [struct.unpack_from("<IIQQQQIIQQ", data, offset + index * size) for index in range(count)]
    table = next((section for section in sections if section[1] == 11), None)          # SHT_DYNSYM
    if table is None:
        raise ValueError("no dynamic symbols")
    strings = sections[table[6]][4]
    result = {}
    for position in range(table[4], table[4] + table[5], 24):
        name, _info, _other, section = struct.unpack_from("<IBBH", data, position)
        start = strings + name
        result[data[start:data.index(b"\0", start)].decode()] = section != 0
    return result


def _is_media(name: str) -> bool:
    return name.startswith(("AMedia", "AMEDIAFORMAT_"))


def patch(hal: bytes, own: bytes) -> bytes:
    """The HAL library linked to `libluzcamio.so`."""
    needed = MEDIA.encode() + b"\0"
    if hal.count(needed) != 1:
        raise ValueError(f"{HAL} names {MEDIA} {hal.count(needed)} times, not once")
    asked = {name for name, defined in symbols(hal).items() if _is_media(name) and not defined}
    given = {name for name, defined in symbols(own).items() if defined}
    if not asked or asked - given:
        raise ValueError(f"{HAL} needs of {MEDIA} what {OWN} lacks: {sorted(asked - given) or 'nothing at all'}")
    return hal.replace(needed, OWN.encode() + b"\0")


def enlist(text: str) -> str:
    """The list of cameras with the host as the source of the back and the front one."""
    found = json.loads(text)
    entries = {entry.get("type"): entry for entry in found["cameras"]}
    for name, file in CAMERAS.items():
        entry = entries.get(name, {})
        if entry.get("filename") != file or "source" in entry:
            raise ValueError(f"{LIST}: not the list this recipe knows")
        entry |= {"source": "video", "file_path": f"/vendor/{SETTINGS}/{name}.source"}
    return json.dumps(found, indent=1) + "\n"


def describe(name: str, text: str) -> str:
    """A camera's description without what the host's pictures cannot serve."""
    source = json.loads(text)
    camera = dict(source[0] if isinstance(source, list) else source)
    if camera.get("android.lens.facing") != [name.upper()]:
        raise ValueError(f"{CAMERAS[name]}: not the description this recipe knows")
    for key in STREAM_LISTS:
        rows = camera.get(key, [])
        camera[key] = [value for at in range(0, len(rows), 4) if rows[at] not in FORMATS_NOT_SERVED
                       for value in rows[at:at + 4]]
    capabilities = "android.request.availableCapabilities"
    camera[capabilities] = [value for value in camera[capabilities] if value not in NOT_SERVED]
    camera = {key: value for key, value in camera.items() if not key.startswith(KEYS_NOT_SERVED)}
    if camera[LEVEL] == ["3"]:                                # level 3 promises raw pictures
        camera[LEVEL] = ["FULL"]
    return json.dumps(camera, indent=1) + "\n"


def extract(vendor_image: Path, work: Path) -> Path:
    """The HAL library and the descriptions out of the vendor partition's APEX (WSL, root)."""
    point, payload, out = work / "mnt-vendor-camera", work / "camera_apex_payload.img", work / "camera"
    point.mkdir(parents=True, exist_ok=True)
    out.mkdir(exist_ok=True)
    subprocess.run(["mount", "-t", "erofs", "-o", "loop,ro", str(vendor_image), str(point)], check=True)
    try:
        with zipfile.ZipFile(point / "apex" / f"{APEX}.apex") as apex, apex.open("apex_payload.img") as src, \
                payload.open("wb") as dst:
            shutil.copyfileobj(src, dst)
    finally:
        subprocess.run(["umount", str(point)], check=True)
    for path in (f"lib64/{HAL}", *(f"etc/config/{file}" for file in (LIST, *CAMERAS.values()))):
        target = out / Path(path).name
        subprocess.run(["debugfs", "-R", f"dump /{path} {target}", str(payload)], check=True, capture_output=True)
        if not target.is_file() or target.stat().st_size == 0:
            raise RuntimeError(f"{path} not found in the {APEX} payload")
    payload.unlink()
    return out


def prepare(vendor_image: Path, folder: Path, work: Path) -> Path:
    """The tree that goes into the vendor partition."""
    catalog(folder)
    parts, tree = extract(vendor_image, work), work / "camera-tree"
    libraries, config = tree / LIBRARIES, tree / SETTINGS / "config"
    for directory in (libraries, config, tree / "etc" / "init"):
        directory.mkdir(parents=True, exist_ok=True)
    own = (folder / OWN).read_bytes()
    (libraries / HAL).write_bytes(patch((parts / HAL).read_bytes(), own))
    (libraries / OWN).write_bytes(own)
    cameras = enlist((parts / LIST).read_text(encoding="utf-8"))
    (config / LIST).write_text(cameras, encoding="utf-8", newline="\n")
    for name, file in CAMERAS.items():
        text = describe(name, (parts / file).read_text(encoding="utf-8"))
        (config / file).write_text(text, encoding="utf-8", newline="\n")
        (tree / SETTINGS / f"{name}.source").write_text(f"{name}\n", encoding="utf-8", newline="\n")
    shutil.copyfile(PACKAGE / RC, tree / "etc" / "init" / RC)
    return tree


def add(tree: Path, prepared: Path) -> list[str]:
    """Copies the prepared files into the vendor partition's tree; returns the added paths."""
    return [*overlay.add_tree(prepared, tree, "lib64"), *overlay.add_tree(prepared, tree, "etc")]
