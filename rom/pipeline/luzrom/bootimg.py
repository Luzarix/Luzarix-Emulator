# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Android boot images, header versions 3 and 4: `boot.img`, `init_boot.img` and `vendor_boot.img`.

Reads the parts direct boot needs: the kernel, the generic and vendor ramdisks, the
vendor command line and the bootconfig. Format: AOSP `system/tools/mkbootimg/include/bootimg/bootimg.h`.
"""

from __future__ import annotations

import struct
from dataclasses import dataclass, field
from pathlib import Path

BOOT_MAGIC = b"ANDROID!"
VENDOR_MAGIC = b"VNDRBOOT"
BOOT_PAGE = 4096
BOOT_HEADER = struct.Struct("<8s4I4I I1536s")          # magic .. header_version, cmdline
VENDOR_HEADER = struct.Struct("<8s5I2048sI16s2IQ")      # magic .. dtb_addr
VENDOR_V4_TAIL = struct.Struct("<4I")                   # ramdisk table size / count / entry size, bootconfig size
RAMDISK_ENTRY = struct.Struct("<3I32s16I")              # size, offset, type, name, board id


def _pages(size: int, page: int) -> int:
    return (size + page - 1) // page * page


def _text(raw: bytes) -> str:
    return raw.split(b"\0", 1)[0].decode("utf-8", "replace")


@dataclass
class BootImage:
    """`boot.img` / `init_boot.img` (v3 / v4)."""
    header_version: int
    kernel: bytes
    ramdisk: bytes
    cmdline: str


@dataclass
class VendorRamdisk:
    name: str
    kind: int                   # 1 platform, 2 recovery, 3 dlkm
    data: bytes


@dataclass
class VendorBootImage:
    """`vendor_boot.img` (v3 / v4)."""
    header_version: int
    page_size: int
    cmdline: str
    ramdisk: bytes              # all vendor ramdisks, concatenated
    dtb: bytes
    bootconfig: str
    ramdisks: list[VendorRamdisk] = field(default_factory=list)


def read_boot(data: bytes) -> BootImage:
    fields = BOOT_HEADER.unpack_from(data)
    magic, kernel_size, ramdisk_size, _os, _header_size = fields[:5]
    header_version, cmdline = fields[9], fields[10]
    if magic != BOOT_MAGIC or header_version not in (3, 4):
        raise ValueError(f"not a boot image v3/v4 (magic {magic!r}, version {header_version})")
    kernel_at = BOOT_PAGE
    ramdisk_at = kernel_at + _pages(kernel_size, BOOT_PAGE)
    return BootImage(header_version, data[kernel_at:kernel_at + kernel_size],
                     data[ramdisk_at:ramdisk_at + ramdisk_size], _text(cmdline))


def _vendor_ramdisks(data: bytes, table_at: int, count: int, entry_size: int, base: int) -> list[VendorRamdisk]:
    entries = []
    for index in range(count):
        size, offset, kind, name, *_board = RAMDISK_ENTRY.unpack_from(data, table_at + index * entry_size)
        entries.append(VendorRamdisk(_text(name), kind, data[base + offset:base + offset + size]))
    return entries


def read_vendor_boot(data: bytes) -> VendorBootImage:
    fields = VENDOR_HEADER.unpack_from(data)
    magic, version, page, _kaddr, _raddr, ramdisk_size, cmdline, _tags, _name, header_size, dtb_size = fields[:11]
    if magic != VENDOR_MAGIC or version not in (3, 4):
        raise ValueError(f"not a vendor boot image v3/v4 (magic {magic!r}, version {version})")
    ramdisk_at = _pages(header_size, page)
    dtb_at = ramdisk_at + _pages(ramdisk_size, page)
    image = VendorBootImage(version, page, _text(cmdline), data[ramdisk_at:ramdisk_at + ramdisk_size],
                            data[dtb_at:dtb_at + dtb_size], "")
    if version == 4:
        table_size, count, entry_size, bootconfig_size = VENDOR_V4_TAIL.unpack_from(data, VENDOR_HEADER.size)
        table_at = dtb_at + _pages(dtb_size, page)
        bootconfig_at = table_at + _pages(table_size, page)
        image.ramdisks = _vendor_ramdisks(data, table_at, count, entry_size, ramdisk_at)
        image.bootconfig = data[bootconfig_at:bootconfig_at + bootconfig_size].decode("utf-8", "replace")
    return image


def extract(boot: Path, init_boot: Path | None, vendor_boot: Path, out: Path) -> dict:
    """Writes kernel, ramdisks, cmdline and bootconfig to `out`; returns a summary."""
    out.mkdir(parents=True, exist_ok=True)
    kernel = read_boot(boot.read_bytes())
    generic = read_boot(init_boot.read_bytes()) if init_boot else kernel
    vendor = read_vendor_boot(vendor_boot.read_bytes())
    (out / "kernel").write_bytes(kernel.kernel)
    (out / "generic_ramdisk").write_bytes(generic.ramdisk)
    (out / "vendor_ramdisk").write_bytes(vendor.ramdisk)
    (out / "cmdline.txt").write_text(" ".join(filter(None, [vendor.cmdline, kernel.cmdline])), encoding="utf-8")
    (out / "bootconfig.txt").write_text(vendor.bootconfig, encoding="utf-8")
    return {"kernel_bytes": len(kernel.kernel), "generic_ramdisk_bytes": len(generic.ramdisk),
            "vendor_ramdisk_bytes": len(vendor.ramdisk), "vendor_ramdisks": [r.name for r in vendor.ramdisks],
            "cmdline": vendor.cmdline, "boot_header": kernel.header_version, "vendor_header": vendor.header_version}
