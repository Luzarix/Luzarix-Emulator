# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Unit tests of the kernel step of the ROM pipeline (rom/pipeline/luzrom/kernel.py, cpio.replace_files)."""

import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import cpio, kernel  # noqa: E402


def newc(name: str, data: bytes, mode: int = 0o100644) -> bytes:
    fields = [1, mode, 0, 0, 1, 0, len(data), 0, 0, 0, 0, len(name) + 1, 0]
    header = b"070701" + b"".join(b"%08X" % value for value in fields)
    body = header + name.encode() + b"\0"
    body += b"\0" * (-len(body) % 4) + data
    return body + b"\0" * (-len(body) % 4)


def archive(*files: tuple[str, bytes]) -> bytes:
    return b"".join(newc(name, data) for name, data in files) + newc(cpio.TRAILER, b"")


def test_replace_files_keeps_everything_else():
    first = archive(("init", b"#!init"), ("lib/modules/a.ko", b"old module"))
    second = archive(("lib/modules/b.ko", b"b"))
    data = first + b"\0" * 12 + second                          # padding between archives
    rewritten, replaced = cpio.replace_files(data, {"lib/modules/a.ko": b"a module of another length"})
    assert replaced == ["lib/modules/a.ko"]
    entries = {entry.name: entry.data for entry in cpio.entries(rewritten)}
    assert entries == {"init": b"#!init", "lib/modules/a.ko": b"a module of another length", "lib/modules/b.ko": b"b"}
    assert rewritten.count(b"\0" * 12 + b"070701") >= 1
    assert cpio.replace_files(data, {}) == (data, [])


def test_dependencies_by_file_name():
    listed = ("/system/lib/modules/mac80211.ko: /lib/modules/cfg80211.ko /lib/modules/rfkill.ko\n"
              "/vendor/lib/modules/x.ko:\n")
    assert kernel.dependencies(listed) == {"mac80211.ko": {"cfg80211.ko", "rfkill.ko"}, "x.ko": set()}


def build(deps: dict[str, set[str]]) -> kernel.Build:
    return kernel.Build(Path("."), "6.12.74-luzarix", {name: Path(name) for name in deps}, deps)


def test_check_dependencies():
    built = build({"mt76.ko": {"mac80211.ko", "cfg80211.ko"}, "mac80211.ko": {"cfg80211.ko"}, "cfg80211.ko": set(),
                   "other.ko": set()})
    image = "/vendor/lib/modules/mt76.ko:\n/system/lib/modules/other.ko:\n"
    # The second stage's lists leave out what the vendor ramdisk loaded first.
    first_stage = frozenset({"mac80211.ko", "cfg80211.ko"})
    assert kernel.check(built, image, ["mt76.ko"], "vendor_dlkm", first_stage) == []
    assert kernel.check(built, image, ["mt76.ko"], "vendor_dlkm") != []
    problems = kernel.check(built, image + "/vendor/lib/modules/gone.ko:\n", ["mt76.ko", "stray.ko"], "vendor_dlkm",
                            first_stage)
    assert problems == ["vendor_dlkm: stray.ko is not in modules.dep",
                        "vendor_dlkm: gone.ko is not in the kernel build"]
    missing = kernel.check(built, "/lib/modules/mac80211.ko:\n", ["mac80211.ko"], "vendor_ramdisk")
    assert missing and "depends on" in missing[0]
