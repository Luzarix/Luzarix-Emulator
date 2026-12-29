# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""GUID partition table disks: the layout Android finds by name (`/dev/block/by-name/<name>`).

Builds a raw disk image: protective MBR, primary and backup GPT, partitions aligned to 1 MiB.
Partition contents come from raw files, Android sparse files or nothing (zeros, kept as holes).
"""

from __future__ import annotations

import struct
import uuid
import zlib
from dataclasses import dataclass
from pathlib import Path
from typing import BinaryIO

SECTOR = 512
ALIGN = 1024 * 1024
ENTRIES = 128
ENTRY_BYTES = 128
ENTRY_SECTORS = ENTRIES * ENTRY_BYTES // SECTOR
LINUX_DATA = uuid.UUID("0FC63DAF-8483-4772-8E79-3D69D8477DE4")
HEADER = struct.Struct("<8sIIIIQQQQ16sQIII")


@dataclass
class Partition:
    name: str
    size: int                       # bytes, rounded up to ALIGN
    source: Path | None = None      # raw or Android sparse file; None = zeros
    first_lba: int = 0

    @property
    def last_lba(self) -> int:
        return self.first_lba + self.size // SECTOR - 1


def _round(value: int) -> int:
    return (value + ALIGN - 1) // ALIGN * ALIGN


def layout(partitions: list[Partition]) -> int:
    """Places the partitions; returns the disk size in bytes (backup GPT included)."""
    offset = ALIGN
    for part in partitions:
        part.size = _round(part.size)
        part.first_lba = offset // SECTOR
        offset += part.size
    return offset + ALIGN


def _entries(partitions: list[Partition], seed: str) -> bytes:
    table = bytearray(ENTRIES * ENTRY_BYTES)
    for index, part in enumerate(partitions):
        unique = uuid.uuid5(uuid.NAMESPACE_URL, f"{seed}/{part.name}")
        name = part.name.encode("utf-16-le").ljust(72, b"\0")
        struct.pack_into("<16s16sQQQ72s", table, index * ENTRY_BYTES, LINUX_DATA.bytes_le,
                         unique.bytes_le, part.first_lba, part.last_lba, 0, name)
    return bytes(table)


def _header(current: int, backup: int, entries_lba: int, last_usable: int, disk: uuid.UUID, crc: int) -> bytes:
    def pack(header_crc: int) -> bytes:
        return HEADER.pack(b"EFI PART", 0x00010000, 92, header_crc, 0, current, backup,
                           34, last_usable, disk.bytes_le, entries_lba, ENTRIES, ENTRY_BYTES, crc)
    return pack(zlib.crc32(pack(0))).ljust(SECTOR, b"\0")


def _protective_mbr(sectors: int) -> bytes:
    mbr = bytearray(SECTOR)
    struct.pack_into("<B3sB3sII", mbr, 446, 0, b"\x00\x02\x00", 0xEE, b"\xff\xff\xff", 1,
                     min(sectors - 1, 0xFFFFFFFF))
    mbr[510:512] = b"\x55\xaa"
    return bytes(mbr)


def write_tables(disk: BinaryIO, partitions: list[Partition], size: int, seed: str) -> None:
    sectors = size // SECTOR
    last = sectors - 1
    disk_guid = uuid.uuid5(uuid.NAMESPACE_URL, seed)
    entries = _entries(partitions, seed)
    crc = zlib.crc32(entries)
    disk.seek(0)
    disk.write(_protective_mbr(sectors))
    disk.write(_header(1, last, 2, last - ENTRY_SECTORS - 1, disk_guid, crc))
    disk.write(entries)
    disk.seek((last - ENTRY_SECTORS) * SECTOR)
    disk.write(entries)
    disk.write(_header(last, 1, last - ENTRY_SECTORS, last - ENTRY_SECTORS - 1, disk_guid, crc))
