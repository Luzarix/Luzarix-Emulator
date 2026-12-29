# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The composer's part of an image (rom/pipeline/luzrom/composer.py) on small stand-ins of the service."""

import hashlib
import json
import re
import struct
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import composer  # noqa: E402

PACKAGE = REPO / "rom" / "packages" / "luzarix-composer"
CONTEXTS = REPO / "rom" / "overlay" / "product-append" / "etc" / "selinux" / "product_file_contexts"
NEEDED = ["liblog.so", composer.REPLACED, *composer.AFTER, "libc.so"]
OWN_SYMBOLS = {composer.SLEEP: True, composer.DEFINE: True}


def elf(symbols: dict[str, bool], text: bytes = b"") -> bytes:
    """A 64-bit ELF with a dynamic symbol table (name -> defined) and nothing else of use."""
    names, table = b"\0", b"\0" * 24
    for name, defined in symbols.items():
        table += struct.pack("<IBBHQQ", len(names), 0x12, 0, 1 if defined else 0, 0, 0)
        names += name.encode() + b"\0"
    names += text
    symbols_at, names_at = 64, 64 + len(table)
    header = b"\x7fELF\x02\x01\x01".ljust(16, b"\0")
    header += struct.pack("<HHIQQQIHHHHHH", 3, 62, 1, 0, 0, names_at + len(names), 0, 64, 0, 0, 64, 3, 0)
    sections = [(0,) * 10, (0, 11, 0, 0, symbols_at, len(table), 2, 0, 8, 24),
                (0, 3, 0, 0, names_at, len(names), 0, 0, 1, 0)]
    return header + table + names + b"".join(struct.pack("<IIQQQQIIQQ", *section) for section in sections)


def service(symbols: dict[str, bool] | None = None) -> bytes:
    named = b"".join(name.encode() + b"\0" for name in NEEDED)
    return elf(symbols or {composer.SLEEP: False, composer.DEFINE: False}, named)


def test_the_service_loads_the_board_s_library_in_the_place_of_another():
    original = service()
    patched = composer.patch(original, NEEDED, elf(OWN_SYMBOLS))
    assert len(patched) == len(original) and patched == original.replace(b"libbase.so", b"libluzh.so")
    with pytest.raises(ValueError, match="does not name"):
        composer.patch(patched, NEEDED, elf(OWN_SYMBOLS))


def test_another_service_is_refused():
    own = elf(OWN_SYMBOLS)
    late = ["libc++.so", composer.REPLACED, "libbinder_ndk.so"]
    with pytest.raises(ValueError, match="does not load"):
        composer.patch(service(), late, own)
    for symbols in ({composer.DEFINE: False}, {composer.SLEEP: True}):
        with pytest.raises(ValueError, match="does not sleep"):
            composer.patch(service(symbols), NEEDED, own)
    with pytest.raises(ValueError, match="does not sleep"):
        composer.patch(service(), NEEDED, elf({composer.SLEEP: True}))


def test_the_stamp_must_fit_the_library(tmp_path):
    (tmp_path / composer.OWN).write_bytes(b"library")
    stamp = {"file": composer.OWN, "sha256": hashlib.sha256(b"library").hexdigest(), "size_bytes": 7, "android_api": 35}
    (tmp_path / composer.STAMP).write_text(json.dumps(stamp), encoding="utf-8")
    assert composer.catalog(tmp_path)["size_bytes"] == 7
    (tmp_path / composer.OWN).write_bytes(b"another")
    with pytest.raises(ValueError, match="the stamp says"):
        composer.catalog(tmp_path)


def test_the_mounts_name_the_folders_the_pipeline_fills():
    text = (PACKAGE / composer.RC).read_text(encoding="utf-8")
    mounts = re.findall(r"^    mount overlay overlay (\S+) ro lowerdir=(\S+):(\S+)$", text, re.M)
    apex = "/apex/com.android.hardware.graphics.composer"
    assert mounts == [(f"{apex}/lib64", f"/vendor/{composer.LIBRARIES}", f"{apex}/lib64"),
                      (f"{apex}/bin/hw", f"/vendor/{composer.PROGRAMS}", f"{apex}/bin/hw")]


def test_init_may_start_the_service_from_its_new_place():
    path = f"/vendor/{composer.PROGRAMS}/{composer.SERVICE}"
    lines = [line.split() for line in CONTEXTS.read_text(encoding="utf-8").splitlines() if line.startswith("/")]
    labels = [label for pattern, label in lines if re.fullmatch(pattern, path)]
    assert labels == ["u:object_r:hal_graphics_composer_default_exec:s0"]
