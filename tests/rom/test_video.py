# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The codec service's part of an image (rom/pipeline/luzrom/video.py) on small stand-ins of Android's libraries."""

import hashlib
import json
import re
import struct
import sys
from pathlib import Path
from xml.etree import ElementTree

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import video  # noqa: E402

PACKAGE = REPO / "rom" / "packages" / "luzarix-video"


def library(*needed: str) -> bytes:
    """A 64-bit ELF whose dynamic section asks for `needed` and nothing else of use."""
    names, entries = b"\0", b""
    for name in needed:
        entries += struct.pack("<QQ", 1, len(names))
        names += name.encode() + b"\0"
    entries += struct.pack("<QQ", 0, 0)
    entries_at, names_at = 64, 64 + len(entries)
    header = b"\x7fELF\x02\x01\x01".ljust(16, b"\0")
    header += struct.pack("<HHIQQQIHHHHHH", 3, 62, 1, 0, 0, names_at + len(names), 0, 64, 0, 0, 64, 3, 0)
    sections = [(0,) * 10, (0, 6, 0, 0, entries_at, len(entries), 2, 0, 8, 16),
                (0, 3, 0, 0, names_at, len(names), 0, 0, 1, 0)]
    return header + entries + names + b"".join(struct.pack("<IIQQQQIIQQ", *section) for section in sections)


def module(folder: Path, **needed: tuple[str, ...]) -> Path:
    for name in video.ROOTS:
        (folder / name).write_bytes(library(*needed.get(name.removesuffix(".so"), ())))
    return folder


def built(folder: Path, libraries: dict[str, str]) -> Path:
    folder.mkdir()
    (folder / video.SERVICE).write_bytes(b"service")
    stamp = {"file": video.SERVICE, "sha256": hashlib.sha256(b"service").hexdigest(), "size_bytes": 7, "android_api": 35,
             "libraries": libraries}
    (folder / video.STAMP).write_text(json.dumps(stamp), encoding="utf-8")
    return folder


def test_a_library_names_what_it_needs():
    assert video.needed(library("libc.so", "libbase.so")) == ["libc.so", "libbase.so"]
    with pytest.raises(ValueError, match="ELF"):
        video.needed(b"text")


def test_the_service_gets_every_library_vendor_programs_may_not_use(tmp_path):
    module(tmp_path, libcodec2=("libbase.so", "liblog.so"), libutils=("libbase.so",))
    (tmp_path / "libbase.so").write_bytes(library("libc.so", "libutils.so"))
    found = video.closure(tmp_path, {"liblog.so", "libc.so"})
    assert found == sorted([*video.ROOTS, "libbase.so"])
    with pytest.raises(ValueError, match="needs liblog.so"):
        video.closure(tmp_path, {"libc.so"})


def test_an_image_with_other_libraries_is_refused(tmp_path, monkeypatch):
    inside = tmp_path / "found" / "inside"
    inside.mkdir(parents=True)
    (inside / "libc++.so").write_bytes(b"library")
    monkeypatch.setattr(video, "extract", lambda image, work: work / "found")
    digest = hashlib.sha256(b"library").hexdigest()
    tree = video.prepare(tmp_path, built(tmp_path / "same", {"libc++.so": digest}), tmp_path)
    placed = {path.relative_to(tree).as_posix() for path in tree.rglob("*") if path.is_file()}
    assert placed == {f"bin/hw/{video.SERVICE}", f"{video.LIBRARIES}/libc++.so", "etc/init/luzarix-video.rc",
                      "etc/vintf/manifest/luzarix-video.xml", "etc/media_codecs_c2.xml"}
    with pytest.raises(ValueError, match="other libraries than this image has: libc.*, libui"):
        video.prepare(tmp_path, built(tmp_path / "other", {"libc++.so": "0", "libui.so": digest}), tmp_path)


def test_the_stamp_must_fit_the_service(tmp_path):
    folder = built(tmp_path / "service", {"libc++.so": "0"})
    assert video.catalog(folder)["size_bytes"] == 7
    (folder / video.SERVICE).write_bytes(b"another")
    with pytest.raises(ValueError, match="the stamp says"):
        video.catalog(folder)


def test_every_offered_decoder_has_its_limits():
    offered = set(re.findall(r'"(c2\.luzarix\.\w+\.decoder)", "([^"]+)"', (PACKAGE / "src/formats.cpp").read_text(encoding="utf-8")))
    listed = ElementTree.parse(PACKAGE / "media_codecs_c2.xml").getroot().iter("MediaCodec")
    assert {(entry.get("name"), entry.get("type")) for entry in listed} == offered and len(offered) == 4


def test_the_service_runs_where_the_policy_has_its_domain():
    program = f"/vendor/bin/hw/{video.SERVICE}"
    assert f"service luzarix-video {program} " in (PACKAGE / "luzarix-video.rc").read_text(encoding="utf-8")
    script = (PACKAGE / "build_video.sh").read_text(encoding="utf-8")
    assert f"NAME={video.SERVICE}\n" in script and f"FOLDER=/vendor/{video.LIBRARIES}\n" in script


def test_the_service_may_take_the_message_queues_of_apps():
    policy = (REPO / "rom/overlay/product-append/etc/selinux/product_sepolicy.cil").read_text(encoding="utf-8")
    rules = [line for line in policy.splitlines() if line.startswith("(allow mediacodec ")]
    assert "(allow mediacodec appdomain (memfd_file (read write getattr map)))" in rules
    assert any(line.startswith("(allow mediacodec self (vsock_socket (create connect ") for line in rules)
