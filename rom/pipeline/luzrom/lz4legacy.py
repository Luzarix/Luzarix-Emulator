# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""LZ4 legacy frames (magic 0x184C2102), the format of Android ramdisks; decompression only.

Several frames may follow each other (ramdisks are concatenated); each frame is a list of blocks,
`u32 compressed size` + LZ4 block data.
"""

from __future__ import annotations

import struct

LEGACY_MAGIC = 0x184C2102
LEGACY_BLOCK = 8 * 1024 * 1024


def _read_length(data: bytes, pos: int, length: int) -> tuple[int, int]:
    if length == 15:
        while True:
            byte = data[pos]
            pos += 1
            length += byte
            if byte != 255:
                break
    return length, pos


def decompress_block(data: bytes) -> bytes:
    """One LZ4 block (no frame header)."""
    out = bytearray()
    pos, end = 0, len(data)
    while pos < end:
        token = data[pos]
        pos += 1
        literals, pos = _read_length(data, pos, token >> 4)
        out += data[pos:pos + literals]
        pos += literals
        if pos >= end:
            break
        offset = data[pos] | data[pos + 1] << 8
        pos += 2
        match, pos = _read_length(data, pos, token & 0x0F)
        match += 4
        start = len(out) - offset
        if offset >= match:
            out += out[start:start + match]
        else:
            for index in range(match):
                out.append(out[start + index])
    return bytes(out)


def decompress(data: bytes) -> bytes:
    """All legacy frames of `data`, concatenated."""
    out = bytearray()
    pos = 0
    while pos + 4 <= len(data):
        (word,) = struct.unpack_from("<I", data, pos)
        if word == LEGACY_MAGIC:
            pos += 4
            continue
        if word == 0 or word > LEGACY_BLOCK * 2:
            break
        out += decompress_block(data[pos + 4:pos + 4 + word])
        pos += 4 + word
    return bytes(out)
