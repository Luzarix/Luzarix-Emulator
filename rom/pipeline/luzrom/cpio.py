# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""cpio "newc" archives (initramfs): read entries, replace file contents; several archives may follow each other."""

from __future__ import annotations

from dataclasses import dataclass

NEWC_MAGIC = b"070701"
HEADER_BYTES = 110
FILESIZE = slice(54, 62)                # header fields: 13 x 8 hex digits after the magic; c_filesize is the 7th
NAMESIZE = slice(94, 102)               # c_namesize, the 12th
TRAILER = "TRAILER!!!"


@dataclass
class Entry:
    name: str
    mode: int
    data: bytes

    @property
    def is_dir(self) -> bool:
        return self.mode & 0o170000 == 0o040000

    @property
    def is_link(self) -> bool:
        return self.mode & 0o170000 == 0o120000


def _align(value: int) -> int:
    return (value + 3) & ~3


def entries(data: bytes) -> list[Entry]:
    """Every entry of every archive in `data`, trailers left out."""
    found = []
    pos = 0
    while True:
        pos = data.find(NEWC_MAGIC, pos)
        if pos < 0 or pos + HEADER_BYTES > len(data):
            return found
        header = data[pos:pos + HEADER_BYTES]
        fields = [int(header[6 + i * 8:14 + i * 8], 16) for i in range(13)]
        mode, size, name_size = fields[1], fields[6], fields[11]
        name_at = pos + HEADER_BYTES
        name = data[name_at:name_at + name_size - 1].decode("utf-8", "replace")
        data_at = _align(name_at + name_size)
        if name != TRAILER:
            found.append(Entry(name, mode, data[data_at:data_at + size]))
        pos = _align(data_at + size)


def replace_files(data: bytes, files: dict[str, bytes]) -> tuple[bytes, list[str]]:
    """`data` with the contents of the named entries replaced and every other byte kept: other entries, the
    trailers and the padding between archives. Lengths change by whole 4-byte steps, so every header stays
    aligned as newc requires. Returns the archives and the names replaced, in archive order."""
    out = bytearray()
    replaced = []
    pos = 0
    while True:
        at = data.find(NEWC_MAGIC, pos)
        if at < 0 or at + HEADER_BYTES > len(data):
            out += data[pos:]
            return bytes(out), replaced
        out += data[pos:at]
        header = data[at:at + HEADER_BYTES]
        size, name_size = int(header[FILESIZE], 16), int(header[NAMESIZE], 16)
        name_at = at + HEADER_BYTES
        data_at = _align(name_at + name_size)
        name = data[name_at:name_at + name_size - 1].decode("utf-8", "replace")
        body = data[data_at:data_at + size]
        if name in files:
            body = files[name]
            header = header[:FILESIZE.start] + b"%08X" % len(body) + header[FILESIZE.stop:]
            replaced.append(name)
        out += header + data[name_at:data_at] + body + b"\0" * (_align(len(body)) - len(body))
        pos = _align(data_at + size)
