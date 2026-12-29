# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Android sparse images (`simg2img`): convert to a raw image, streaming, without loading it whole.

Format: AOSP `system/core/libsparse/sparse_format.h`.
"""

from __future__ import annotations

import struct
from pathlib import Path
from typing import BinaryIO

SPARSE_MAGIC = 0xED26FF3A
FILE_HEADER = struct.Struct("<I4H4I")      # magic, major, minor, header size, chunk header size, block size, blocks, chunks, crc
CHUNK_HEADER = struct.Struct("<2H2I")      # type, reserved, blocks, total size
CHUNK_RAW, CHUNK_FILL, CHUNK_DONT_CARE, CHUNK_CRC32 = 0xCAC1, 0xCAC2, 0xCAC3, 0xCAC4
COPY_STEP = 16 * 1024 * 1024


def is_sparse(path: Path) -> bool:
    with path.open("rb") as f:
        head = f.read(4)
    return len(head) == 4 and struct.unpack("<I", head)[0] == SPARSE_MAGIC


def _copy(src: BinaryIO, dst: BinaryIO, size: int) -> None:
    while size > 0:
        chunk = src.read(min(size, COPY_STEP))
        if not chunk:
            raise ValueError("sparse image ends inside a raw chunk")
        dst.write(chunk)
        size -= len(chunk)


def _fill(dst: BinaryIO, pattern: bytes, size: int) -> None:
    block = pattern * (COPY_STEP // 4)
    while size > 0:
        step = min(size, len(block))
        dst.write(block[:step])
        size -= step


def _header(src: BinaryIO, source: Path) -> tuple[int, int, int, int, int]:
    magic, _major, _minor, header_size, chunk_header, block, blocks, chunks, _crc = FILE_HEADER.unpack(
        src.read(FILE_HEADER.size))
    if magic != SPARSE_MAGIC:
        raise ValueError(f"{source} is not a sparse image")
    return header_size, chunk_header, block, blocks, chunks


def raw_size(source: Path) -> int:
    """Size of the raw image that `source` expands to."""
    with source.open("rb") as src:
        _header_size, _chunk_header, block, blocks, _chunks = _header(src, source)
    return block * blocks


def unsparse_into(source: Path, dst: BinaryIO, offset: int) -> int:
    """Expands `source` into the open file `dst` at `offset`; holes and zero fills are skipped with
    seek, so a sparse target stays sparse. Returns the raw size."""
    with source.open("rb") as src:
        header_size, chunk_header, block, blocks, chunks = _header(src, source)
        src.seek(header_size)
        dst.seek(offset)
        for _ in range(chunks):
            kind, _reserved, count, total = CHUNK_HEADER.unpack(src.read(CHUNK_HEADER.size))
            src.seek(chunk_header - CHUNK_HEADER.size, 1)
            size = count * block
            if kind == CHUNK_RAW:
                _copy(src, dst, size)
            elif kind == CHUNK_FILL:
                pattern = src.read(4)
                if pattern == bytes(4):
                    dst.seek(size, 1)
                else:
                    _fill(dst, pattern, size)
            elif kind == CHUNK_DONT_CARE:
                dst.seek(size, 1)
            elif kind == CHUNK_CRC32:
                src.read(total - chunk_header)
            else:
                raise ValueError(f"unknown sparse chunk type 0x{kind:04X}")
    return blocks * block


def unsparse(source: Path, target: Path) -> int:
    """Writes the raw image of `source` to `target`; returns its size in bytes."""
    with target.open("wb") as dst:
        size = unsparse_into(source, dst, 0)
        dst.truncate(size)
    return size
