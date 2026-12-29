# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Unit tests of `luzrom.lp` (synthetic super image) and `luzrom.overlay.set_props` (stage A3)."""

import hashlib
import io
import struct
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import lp, overlay  # noqa: E402


def _super_image(partitions, groups, device_size=64 * 1024 * 1024, flags=lp.HEADER_FLAG_VIRTUAL_AB):
    """A minimal raw super: geometry + slot-0 metadata (v10.2) + partition data; returns (bytes, data map)."""
    extents, entries, data = [], [], {}
    next_sector = 2048
    for name, size, attributes, group_index, fill in partitions:
        first = len(extents)
        if size:
            extents.append(struct.pack("<QIQI", size // lp.SECTOR, lp.TARGET_LINEAR, next_sector, 0))
            data[name] = (next_sector * lp.SECTOR, bytes([fill]) * size)
            next_sector += size // lp.SECTOR
        entries.append(struct.pack("<36sIIII", name.encode(), attributes, first, len(extents) - first, group_index))
    group_table = [struct.pack("<36sIQ", name.encode(), 0, maximum) for name, maximum in groups]
    device = struct.pack("<QIIQ36sI", 2048, 1024 * 1024, 0, device_size, b"super", 0)
    tables, descriptors = b"", []
    for table, size in ((entries, 52), (extents, 24), (group_table, 48), ([device], 64)):
        descriptors.append((len(tables), len(table), size))
        tables += b"".join(table)
    header_size = 128 + 4 + 124
    fields = [lp.HEADER_MAGIC, 10, 2, header_size, b"\0" * 32, len(tables), hashlib.sha256(tables).digest()]
    for descriptor in descriptors:
        fields += list(descriptor)
    head = struct.pack("<IHHI32sI32s" + "III" * 4, *fields) + struct.pack("<I", flags) + b"\0" * 124
    head = head[:12] + hashlib.sha256(head).digest() + head[44:]

    geometry = struct.pack("<II32sIII", lp.GEOMETRY_MAGIC, 52, b"\0" * 32, 65536, 3, 4096)
    geometry = geometry[:8] + hashlib.sha256(geometry).digest() + geometry[40:]
    image = bytearray(next_sector * lp.SECTOR)
    image[4096:4096 + len(geometry)] = geometry
    image[8192:8192 + len(geometry)] = geometry
    image[12288:12288 + len(head) + len(tables)] = head + tables
    for offset, payload in data.values():
        image[offset:offset + len(payload)] = payload
    return bytes(image), {name: payload for name, (_, payload) in data.items()}


def test_super_metadata_and_extract():
    raw, data = _super_image(
        [("system_a", 8192, lp.ATTR_READONLY, 1, 0x11), ("system_b", 0, lp.ATTR_READONLY, 2, 0),
         ("vendor_a", 4096, lp.ATTR_READONLY, 1, 0x22)],
        [("default", 0), ("main_a", 32 * 1024 * 1024), ("main_b", 32 * 1024 * 1024)])
    src = io.BytesIO(raw)
    metadata = lp.read_metadata(src)
    assert (metadata.major, metadata.minor, metadata.metadata_slot_count) == (10, 2, 3)
    assert [p.name for p in metadata.partitions] == ["system_a", "system_b", "vendor_a"]
    assert metadata.partition("system_a").size == 8192 and metadata.partition("system_b").size == 0
    assert metadata.partition("vendor_a").group == "main_a"
    out = io.BytesIO()
    assert lp.extract(src, metadata.partition("vendor_a"), out) == 4096
    assert out.getvalue() == data["vendor_a"]


def test_lpmake_args_keep_layout_and_override_size(tmp_path):
    raw, _ = _super_image([("system_a", 8192, lp.ATTR_READONLY, 1, 1)], [("default", 0), ("main_a", 1 << 25)])
    metadata = lp.read_metadata(io.BytesIO(raw))
    args = lp.lpmake_args(metadata, {"system_a": tmp_path / "s.img"}, {"system_a": 12288}, tmp_path / "out.img")
    joined = " ".join(args)
    assert "--device-size 67108864" in joined and "--metadata-slots 3" in joined
    assert "--group main_a:33554432" in joined and "default:" not in joined
    assert "--partition system_a:readonly:12288:main_a" in joined
    assert "--virtual-ab" in args and args[-2:] == ["--output", str(tmp_path / "out.img")]


def test_corrupt_metadata_is_refused():
    raw, _ = _super_image([("system_a", 4096, 1, 1, 1)], [("default", 0), ("main_a", 1 << 24)])
    broken = bytearray(raw)
    broken[12288 + 300] ^= 0xFF     # inside the tables
    with pytest.raises(lp.LpError, match="tables checksum"):
        lp.read_metadata(io.BytesIO(bytes(broken)))


def test_set_props_replaces_and_appends(tmp_path, monkeypatch):
    monkeypatch.setattr(overlay.os, "chown", lambda *args: None, raising=False)
    prop = tmp_path / "build.prop"
    prop.write_text("# header\nro.dalvik.vm.native.bridge=0\nro.other=1\n", encoding="utf-8")
    overlay.set_props(prop, overlay.DIGITALIS_PROPS)
    lines = prop.read_text(encoding="utf-8").splitlines()
    assert "ro.dalvik.vm.native.bridge=libberberis_arm64.so" in lines
    assert "ro.dalvik.vm.native.bridge=0" not in lines and "ro.other=1" in lines
    assert "ro.enable.native.bridge.exec=1" in lines and "ro.dalvik.vm.isa.arm64=x86_64" in lines
