# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Linux bootconfig appended to the initramfs (`androidboot.*`).

Layout (Documentation/admin-guide/bootconfig.rst): initrd, then the key = value text padded with
NUL to 4 bytes, its size (le32), its checksum (le32, byte sum) and the magic `#BOOTCONFIG\\n`.
The kernel reads it when the command line has `bootconfig`.
"""

from __future__ import annotations

import struct

MAGIC = b"#BOOTCONFIG\n"


def render(params: dict[str, str]) -> bytes:
    """`key = "value"` lines in key order."""
    lines = [f'{key} = "{value}"\n' for key, value in sorted(params.items())]
    return "".join(lines).encode("utf-8")


def parse(text: str) -> dict[str, str]:
    """Reads `key=value` or `key = "value"` lines (the vendor_boot bootconfig section)."""
    params = {}
    for line in text.splitlines():
        if "=" not in line or line.lstrip().startswith("#"):
            continue
        key, value = line.split("=", 1)
        params[key.strip()] = value.strip().strip('"')
    return params


def trailer(params: dict[str, str]) -> bytes:
    """The bytes to append to an initrd."""
    data = render(params) + b"\0"
    data += b"\0" * (-len(data) % 4)
    checksum = sum(data) & 0xFFFFFFFF
    return data + struct.pack("<II", len(data), checksum) + MAGIC


def read_trailer(initrd: bytes) -> dict[str, str] | None:
    """The bootconfig appended to `initrd`, or None."""
    if not initrd.endswith(MAGIC):
        return None
    size, checksum = struct.unpack_from("<II", initrd, len(initrd) - len(MAGIC) - 8)
    start = len(initrd) - len(MAGIC) - 8 - size
    data = initrd[start:start + size]
    if sum(data) & 0xFFFFFFFF != checksum:
        raise ValueError("bootconfig checksum mismatch")
    return parse(data.rstrip(b"\0").decode("utf-8"))
