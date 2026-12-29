# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The cameras' part of an image (rom/pipeline/luzrom/camera.py) on small stand-ins of the HAL's files."""

import hashlib
import json
import re
import struct
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import camera  # noqa: E402

PACKAGE = REPO / "rom" / "packages" / "luzarix-camera"


def library(symbols: dict[str, bool], text: bytes = b"") -> bytes:
    """A 64-bit ELF with a dynamic symbol table (name -> defined) and nothing else of use."""
    names, table = b"\0", b"\0" * 24
    for name, defined in symbols.items():
        table += struct.pack("<IBBHQQ", len(names), 0x12, 0, 1 if defined else 0, 0, 0)
        names += name.encode() + b"\0"
    names += text
    symbols_at, names_at = 64, 64 + len(table)
    sections_at = names_at + len(names)
    header = b"\x7fELF\x02\x01\x01".ljust(16, b"\0")
    header += struct.pack("<HHIQQQIHHHHHH", 3, 62, 1, 0, 0, sections_at, 0, 64, 0, 0, 64, 3, 0)
    sections = [(0,) * 10, (0, 11, 0, 0, symbols_at, len(table), 2, 0, 8, 24),
                (0, 3, 0, 0, names_at, len(names), 0, 0, 1, 0)]
    return header + table + names + b"".join(struct.pack("<IIQQQQIIQQ", *section) for section in sections)


def test_the_library_is_linked_to_the_board_s():
    hal = library({"AMediaCodec_start": False, "AMEDIAFORMAT_KEY_MIME": False, "malloc": False, "Create": True},
                  b"libmediandk.so\0libc.so\0")
    own = library({"AMediaCodec_start": True, "AMEDIAFORMAT_KEY_MIME": True})
    patched = camera.patch(hal, own)
    assert len(patched) == len(hal) and patched == hal.replace(b"libmediandk.so", b"libluzcamio.so")
    with pytest.raises(ValueError, match="0 times"):
        camera.patch(patched, own)


def test_a_library_that_needs_more_is_refused():
    hal = library({"AMediaCodec_start": False, "AMediaMuxer_new": False}, b"libmediandk.so\0")
    with pytest.raises(ValueError, match="AMediaMuxer_new"):
        camera.patch(hal, library({"AMediaCodec_start": True, "AMediaMuxer_new": False}))
    with pytest.raises(ValueError, match="nothing at all"):
        camera.patch(library({"malloc": False}, b"libmediandk.so\0"), library({}))


def test_the_list_names_the_host_as_the_source_of_two_cameras():
    cameras = [{"type": name, "filename": f"emu_camera_{name}.json"} for name in ("back", "front", "depth")]
    made = json.loads(camera.enlist(json.dumps({"cameras": cameras})))["cameras"]
    assert [entry.get("source") for entry in made] == ["video", "video", None]
    assert made[1]["file_path"] == "/vendor/etc/luzarix-camera/front.source"
    for other in ({"cameras": made}, {"cameras": cameras[1:]}):
        with pytest.raises(ValueError, match="emu_camera_main.json"):
            camera.enlist(json.dumps(other))


def test_a_description_promises_what_the_host_can_serve():
    back = {"android.lens.facing": ["BACK"], camera.LEVEL: ["3"], "android.depth.depthIsExclusive": ["FALSE"],
            "android.request.availableCapabilities": ["BACKWARD_COMPATIBLE", "RAW", "DYNAMIC_RANGE_TEN_BIT"],
            camera.STREAM_LISTS[0]: ["32", "1856", "1392", "OUTPUT", "35", "640", "480", "OUTPUT",
                                     "54", "640", "480", "OUTPUT"]}
    made = json.loads(camera.describe("back", json.dumps(back)))
    assert made[camera.LEVEL] == ["FULL"] and "android.depth.depthIsExclusive" not in made
    assert made["android.request.availableCapabilities"] == ["BACKWARD_COMPATIBLE"]
    assert made[camera.STREAM_LISTS[0]] == ["35", "640", "480", "OUTPUT"]


def test_a_camera_of_several_parts_becomes_one():
    front = {"android.lens.facing": ["FRONT"], camera.LEVEL: ["FULL"], "android.logicalMultiCamera.physicalIds": ["51"],
             "android.request.availableCapabilities": ["BACKWARD_COMPATIBLE", "LOGICAL_MULTI_CAMERA"]}
    made = json.loads(camera.describe("front", json.dumps([front, {}, {}])))
    assert isinstance(made, dict) and "android.logicalMultiCamera.physicalIds" not in made
    assert made["android.request.availableCapabilities"] == ["BACKWARD_COMPATIBLE"]
    with pytest.raises(ValueError, match="emu_camera_front.json"):
        camera.describe("front", json.dumps({**made, "android.lens.facing": ["BACK"]}))


def test_the_stamp_must_fit_the_library(tmp_path):
    (tmp_path / camera.OWN).write_bytes(b"library")
    stamp = {"file": camera.OWN, "sha256": hashlib.sha256(b"library").hexdigest(), "size_bytes": 7, "android_api": 35}
    (tmp_path / camera.STAMP).write_text(json.dumps(stamp), encoding="utf-8")
    assert camera.catalog(tmp_path)["size_bytes"] == 7
    (tmp_path / camera.OWN).write_bytes(b"another")
    with pytest.raises(ValueError, match="the stamp says"):
        camera.catalog(tmp_path)


def test_the_mounts_name_the_folders_the_pipeline_fills():
    text = (PACKAGE / camera.RC).read_text(encoding="utf-8")
    mounts = re.findall(r"^    mount overlay overlay (\S+) ro lowerdir=(\S+):(\S+)$", text, re.M)
    apex = f"/apex/{camera.APEX}"
    assert mounts == [(f"{apex}/lib64", f"/vendor/{camera.LIBRARIES}", f"{apex}/lib64"),
                      (f"{apex}/etc/config", f"/vendor/{camera.SETTINGS}/config", f"{apex}/etc/config")]
