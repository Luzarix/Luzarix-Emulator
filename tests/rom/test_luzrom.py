# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Unit tests of rom/pipeline/luzrom on synthetic data (formats used by the A1 boot spike and stage A3)."""

import re
import struct
import sys
import zlib
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import bootconfig, bootimg, cpio, erofs, gpt, lz4legacy, partition, sparse  # noqa: E402


def test_bootconfig_trailer_round_trip():
    params = {"androidboot.slot_suffix": "_a", "androidboot.hardware": "cutf_cvm"}
    initrd = b"\x02\x21\x4c\x18" + b"ramdisk" + bootconfig.trailer(params)
    assert initrd.endswith(bootconfig.MAGIC)
    assert bootconfig.read_trailer(initrd) == params
    size = struct.unpack_from("<I", initrd, len(initrd) - 20)[0]
    assert size % 4 == 0


def test_bootconfig_parse_vendor_section():
    text = 'androidboot.hardware=cutf_cvm\nkernel.x = "16384"\n# comment\n'
    assert bootconfig.parse(text) == {"androidboot.hardware": "cutf_cvm", "kernel.x": "16384"}


def test_gpt_layout_is_aligned_and_tables_check(tmp_path):
    parts = [gpt.Partition("misc", 1), gpt.Partition("super", 3 * 1024 * 1024)]
    size = gpt.layout(parts)
    assert all(p.first_lba * gpt.SECTOR % gpt.ALIGN == 0 for p in parts)
    disk = tmp_path / "disk.img"
    with disk.open("w+b") as f:
        f.truncate(size)
        gpt.write_tables(f, parts, size, "test")
    data = disk.read_bytes()
    header = bytearray(data[512:512 + 92])
    stored_crc = struct.unpack_from("<I", header, 16)[0]
    struct.pack_into("<I", header, 16, 0)
    assert data[512:520] == b"EFI PART" and zlib.crc32(bytes(header)) == stored_crc
    entries = data[1024:1024 + gpt.ENTRIES * gpt.ENTRY_BYTES]
    assert zlib.crc32(entries) == struct.unpack_from("<I", data, 512 + 88)[0]
    assert entries[56:56 + 8].decode("utf-16-le") == "misc"
    assert data[-512:-504] == b"EFI PART" and data[510:512] == b"\x55\xaa"


def _sparse_image(path: Path) -> bytes:
    block = 4096
    raw = b"R" * block
    chunks = [
        struct.pack("<2H2I", sparse.CHUNK_RAW, 0, 1, 12 + block) + raw,
        struct.pack("<2H2I", sparse.CHUNK_FILL, 0, 2, 16) + b"\xab\xcd\xab\xcd",
        struct.pack("<2H2I", sparse.CHUNK_DONT_CARE, 0, 1, 12),
    ]
    header = struct.pack("<I4H4I", sparse.SPARSE_MAGIC, 1, 0, 28, 12, block, 4, len(chunks), 0)
    path.write_bytes(header + b"".join(chunks))
    return raw + b"\xab\xcd" * block + b"\0" * block


def test_sparse_expands_raw_fill_and_holes(tmp_path):
    source = tmp_path / "image.simg"
    expected = _sparse_image(source)
    assert sparse.is_sparse(source) and sparse.raw_size(source) == len(expected)
    target = tmp_path / "image.raw"
    assert sparse.unsparse(source, target) == len(expected)
    assert target.read_bytes() == expected


def test_lz4_literals_and_overlapping_match():
    block = bytes([0x36]) + b"abc" + struct.pack("<H", 3)          # 3 literals, match 4 + 6 at offset 3
    frame = struct.pack("<I", lz4legacy.LEGACY_MAGIC) + struct.pack("<I", len(block)) + block
    assert lz4legacy.decompress(frame) == b"abc" + b"abcabcabca"


def _newc(name: str, data: bytes, mode: int = 0o100644) -> bytes:
    fields = [0, mode, 0, 0, 1, 0, len(data), 0, 0, 0, 0, len(name) + 1, 0]
    header = b"070701" + b"".join(f"{v:08X}".encode() for v in fields)
    body = header + name.encode() + b"\0"
    body += b"\0" * (-len(body) % 4) + data
    return body + b"\0" * (-len(body) % 4)


def test_cpio_reads_entries_and_skips_trailer():
    archive = _newc("first_stage_ramdisk/fstab.cf", b"line\n") + _newc("TRAILER!!!", b"")
    entries = cpio.entries(archive + archive)
    assert [e.name for e in entries] == ["first_stage_ramdisk/fstab.cf"] * 2
    assert entries[0].data == b"line\n" and not entries[0].is_dir


def test_boot_image_v4_parts():
    kernel, ramdisk = b"K" * 5000, b"R" * 100
    header = bootimg.BOOT_HEADER.pack(bootimg.BOOT_MAGIC, len(kernel), len(ramdisk), 0, 1580,
                                      0, 0, 0, 0, 4, b"console=hvc0")
    image = header.ljust(4096, b"\0") + kernel.ljust(8192, b"\0") + ramdisk
    parsed = bootimg.read_boot(image)
    assert (parsed.header_version, parsed.kernel, parsed.ramdisk, parsed.cmdline) == (4, kernel, ramdisk, "console=hvc0")


def test_cuttlefish_os_disk_layout(tmp_path):
    from luzrom import cuttlefish_disk
    images = tmp_path / "img"
    images.mkdir()
    for name in ("boot", "init_boot", "vendor_boot", "vbmeta", "vbmeta_system", "vbmeta_vendor_dlkm",
                 "vbmeta_system_dlkm", "super"):
        (images / f"{name}.img").write_bytes(b"AVB0" if name.startswith("vbmeta") else b"\1" * 4096)
    names = [p.name for p in cuttlefish_disk.partitions(images, 2048)]
    assert names[0] == "misc" and "super" in names and names[-1] == "frp"
    assert {"vbmeta_a", "vbmeta_system_a", "userdata", "metadata"} <= set(names)
    disk = tmp_path / "os.img"
    size = cuttlefish_disk.build(images, disk, userdata_mib=8)
    assert disk.stat().st_size == size and disk.read_bytes()[512:520] == b"EFI PART"


def test_only_the_apps_of_product_are_compressed(tmp_path, monkeypatch):
    """The computer reads files of an image without mounting it, and only plain ones."""
    ran = []
    monkeypatch.setattr(erofs, "_run", lambda *args: ran.append(args))
    erofs.build(tmp_path, tmp_path / "plain.img", tmp_path / "contexts", "id")
    erofs.build(tmp_path, tmp_path / "product.img", tmp_path / "contexts", "id", packed_apps=True)
    assert not any("-z" in str(word) or "hints" in str(word) for word in ran[0])
    assert "-zlz4hc,9" in ran[1]
    rules = [line.split(" ") for line in (tmp_path / "product.hints").read_text().splitlines()]

    def cluster(path: str) -> int:
        return next(int(size) for size, rule in rules if re.search(rule, path))
    assert cluster("app/org.chromium.chrome/org.chromium.chrome.apk") == cluster("priv-app/A/A.apk") == 65536
    assert cluster("etc/build.prop") == cluster("overlay/app/x.apk") == cluster("wallpaper/image/x") == 0
    assert partition.PACKED_APPS in partition.MOUNT_POINTS
