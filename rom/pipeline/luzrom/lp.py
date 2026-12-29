# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Logical partitions of an Android `super` image (liblp metadata, `system/core/fs_mgr/liblp`).

Reads the geometry and the slot-0 metadata of a raw super image, lists its block devices, groups
and partitions, and copies a partition's extents out. Writing a new super image is left to
`lpmake` (WSL): `lpmake_args` turns the parsed layout into its command line.
"""

from __future__ import annotations

import hashlib
import struct
from dataclasses import dataclass, field
from pathlib import Path
from typing import BinaryIO

SECTOR = 512
RESERVED_BYTES = 4096
GEOMETRY_SIZE = 4096
GEOMETRY_MAGIC = 0x616C4467
HEADER_MAGIC = 0x414C5030
TARGET_LINEAR, TARGET_ZERO = 0, 1
ATTR_READONLY = 1
HEADER_FLAG_VIRTUAL_AB = 1

_GEOMETRY = struct.Struct("<II32sIII")
_HEADER_V1_0 = struct.Struct("<IHHI32sI32s" + "III" * 4)
_PARTITION = struct.Struct("<36sIIII")
_EXTENT = struct.Struct("<QIQI")
_GROUP = struct.Struct("<36sIQ")
_BLOCK_DEVICE = struct.Struct("<QIIQ36sI")


class LpError(Exception):
    pass


@dataclass
class Extent:
    sectors: int
    target_type: int
    target_sector: int
    source: int


@dataclass
class Partition:
    name: str
    attributes: int
    group: str
    extents: list[Extent] = field(default_factory=list)

    @property
    def size(self) -> int:
        return sum(extent.sectors for extent in self.extents) * SECTOR


@dataclass
class Group:
    name: str
    flags: int
    maximum_size: int


@dataclass
class BlockDevice:
    name: str
    first_logical_sector: int
    alignment: int
    alignment_offset: int
    size: int
    flags: int


@dataclass
class Metadata:
    metadata_max_size: int
    metadata_slot_count: int
    logical_block_size: int
    major: int
    minor: int
    header_flags: int
    partitions: list[Partition]
    groups: list[Group]
    block_devices: list[BlockDevice]

    def partition(self, name: str) -> Partition:
        for partition in self.partitions:
            if partition.name == name:
                return partition
        raise LpError(f"no logical partition {name!r}")


def _name(raw: bytes) -> str:
    return raw.split(b"\0", 1)[0].decode("ascii")


def read_metadata(src: BinaryIO) -> Metadata:
    """Geometry and slot-0 metadata of a raw super image."""
    src.seek(RESERVED_BYTES)
    raw = src.read(GEOMETRY_SIZE)
    magic, struct_size, checksum, max_size, slots, block_size = _GEOMETRY.unpack_from(raw)
    if magic != GEOMETRY_MAGIC:
        raise LpError("not a super image: no LP geometry")
    blank = raw[:8] + b"\0" * 32 + raw[40:struct_size]
    if hashlib.sha256(blank).digest() != checksum:
        raise LpError("LP geometry checksum mismatch")

    src.seek(RESERVED_BYTES + 2 * GEOMETRY_SIZE)
    head = src.read(_HEADER_V1_0.size)
    fields = _HEADER_V1_0.unpack(head)
    magic, major, minor, header_size, header_sum, tables_size, tables_sum = fields[:7]
    if magic != HEADER_MAGIC:
        raise LpError("LP metadata header magic mismatch")
    src.seek(RESERVED_BYTES + 2 * GEOMETRY_SIZE)
    header = src.read(header_size)
    if hashlib.sha256(header[:12] + b"\0" * 32 + header[44:]).digest() != header_sum:
        raise LpError("LP metadata header checksum mismatch")
    header_flags = struct.unpack_from("<I", header, _HEADER_V1_0.size)[0] if header_size > _HEADER_V1_0.size else 0
    tables = src.read(tables_size)
    if hashlib.sha256(tables).digest() != tables_sum:
        raise LpError("LP metadata tables checksum mismatch")

    descriptors = [fields[7 + 3 * i: 10 + 3 * i] for i in range(4)]

    def entries(index: int, layout: struct.Struct) -> list[tuple]:
        offset, count, size = descriptors[index]
        return [layout.unpack_from(tables, offset + i * size) for i in range(count)]

    extents = [Extent(*entry) for entry in entries(1, _EXTENT)]
    groups = [Group(_name(n), flags, maximum) for n, flags, maximum in entries(2, _GROUP)]
    partitions = [Partition(_name(n), attrs, groups[group].name, extents[first:first + count])
                  for n, attrs, first, count, group in entries(0, _PARTITION)]
    devices = [BlockDevice(_name(n), first, align, align_offset, size, flags)
               for first, align, align_offset, size, n, flags in entries(3, _BLOCK_DEVICE)]
    return Metadata(max_size, slots, block_size, major, minor, header_flags, partitions, groups, devices)


def extract(src: BinaryIO, partition: Partition, dst: BinaryIO, chunk: int = 4 * 1024 * 1024) -> int:
    """Copies a logical partition out of a raw super image; returns its size."""
    for extent in partition.extents:
        remaining = extent.sectors * SECTOR
        if extent.target_type == TARGET_ZERO:
            dst.seek(remaining, 1)
            continue
        if extent.target_type != TARGET_LINEAR or extent.source != 0:
            raise LpError(f"{partition.name}: unsupported extent {extent}")
        src.seek(extent.target_sector * SECTOR)
        while remaining:
            data = src.read(min(chunk, remaining))
            if not data:
                raise LpError(f"{partition.name}: super image ends inside an extent")
            dst.write(data)
            remaining -= len(data)
    dst.truncate()
    return partition.size


def lpmake_args(metadata: Metadata, images: dict[str, Path], sizes: dict[str, int], output: Path,
                sparse: bool = False) -> list[str]:
    """`lpmake` command line rebuilding `metadata` with new partition images and sizes.

    `sizes` overrides a partition's size (bytes, from the new image); other partitions keep theirs.
    """
    if len(metadata.block_devices) != 1:
        raise LpError("only single-device super images are supported")
    device = metadata.block_devices[0]
    args = ["--metadata-size", str(metadata.metadata_max_size), "--metadata-slots", str(metadata.metadata_slot_count),
            "--super-name", device.name, "--device-size", str(device.size),
            "--alignment", str(device.alignment), "--alignment-offset", str(device.alignment_offset),
            "--block-size", str(metadata.logical_block_size)]
    for group in metadata.groups:
        if group.name != "default":
            args += ["--group", f"{group.name}:{group.maximum_size}"]
    for partition in metadata.partitions:
        attributes = "readonly" if partition.attributes & ATTR_READONLY else "none"
        size = sizes.get(partition.name, partition.size)
        args += ["--partition", f"{partition.name}:{attributes}:{size}:{partition.group}"]
        if partition.name in images:
            args += ["--image", f"{partition.name}={images[partition.name]}"]
    if metadata.header_flags & HEADER_FLAG_VIRTUAL_AB:
        args.append("--virtual-ab")
    if sparse:
        args.append("--sparse")
    return args + ["--output", str(output)]
