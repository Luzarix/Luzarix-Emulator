# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds a GPT disk image from partition sources (raw, Android sparse, empty), keeping holes sparse."""

from __future__ import annotations

import os
import sys
from pathlib import Path

from luzrom import gpt, sparse

COPY_STEP = 16 * 1024 * 1024


def _mark_sparse(path: Path) -> None:
    """NTFS keeps unwritten ranges unallocated only for files flagged sparse (no admin needed)."""
    if sys.platform != "win32":
        return
    import ctypes
    from ctypes import wintypes
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.CreateFileW.restype = wintypes.HANDLE
    handle = kernel32.CreateFileW(str(path), 0xC0000000, 0, None, 3, 0x80, None)
    if handle in (None, wintypes.HANDLE(-1).value):
        raise OSError(ctypes.get_last_error(), "CreateFileW", str(path))
    returned = wintypes.DWORD()
    ok = kernel32.DeviceIoControl(handle, 0x000900C4, None, 0, None, 0, ctypes.byref(returned), None)
    kernel32.CloseHandle(handle)
    if not ok:
        raise OSError(ctypes.get_last_error(), "FSCTL_SET_SPARSE", str(path))


def _extend(disk, size: int) -> None:
    """Sets the file size by writing its last byte; `truncate` on Windows fills the gap with zeros
    (allocated), which would defeat the sparse flag."""
    disk.seek(size - 1)
    disk.write(bytes(1))


def _copy_raw(source: Path, disk, offset: int) -> None:
    disk.seek(offset)
    with source.open("rb") as src:
        while chunk := src.read(COPY_STEP):
            if chunk.count(0) == len(chunk):
                disk.seek(len(chunk), os.SEEK_CUR)
            else:
                disk.write(chunk)


def build(target: Path, partitions: list[gpt.Partition], seed: str) -> int:
    """Writes the disk; returns its size in bytes."""
    for part in partitions:
        if part.source and part.size == 0:
            part.size = sparse.raw_size(part.source) if sparse.is_sparse(part.source) else part.source.stat().st_size
    size = gpt.layout(partitions)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(b"")
    _mark_sparse(target)
    with target.open("r+b") as disk:
        _extend(disk, size)
        for part in partitions:
            if part.source is None:
                continue
            offset = part.first_lba * gpt.SECTOR
            if sparse.is_sparse(part.source):
                sparse.unsparse_into(part.source, disk, offset)
            else:
                _copy_raw(part.source, disk, offset)
        gpt.write_tables(disk, partitions, size, seed)
    return size
