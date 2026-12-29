# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The licence texts of the runtime pack (ADR 0010, 0019): copied from the sources, and required."""

import sys
from pathlib import Path
from types import SimpleNamespace

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "host" / "runtime" / "tools"))

import build_pack  # noqa: E402


def test_a_component_without_its_licence_text_is_named(tmp_path):
    parts = {"crosvm.exe": "crosvm", "gfxstream_backend.dll": "gfxstream", "r8Brain.dll": "r8brain"}
    for name in parts:
        (tmp_path / name).write_bytes(b"MZ")
    assert build_pack.missing_licenses(tmp_path) == sorted(
        f"{name}: no licence text in third-party/{part}/" for name, part in parts.items())
    for part in parts.values():
        (tmp_path / "third-party" / part).mkdir(parents=True)
        (tmp_path / "third-party" / part / "LICENSE").write_text("text", encoding="utf-8")
    assert build_pack.missing_licenses(tmp_path) == []


def test_licence_texts_are_copied_from_the_sources(tmp_path):
    crosvm, gfxstream, r8brain = (tmp_path / name for name in ("crosvm", "gfxstream", "r8brain"))
    for folder in (crosvm, gfxstream, r8brain):
        folder.mkdir()
    (crosvm / "LICENSE").write_text("crosvm text", encoding="utf-8")
    (gfxstream / "LICENSE").write_text("gfxstream text", encoding="utf-8")
    for part in build_pack.GFXSTREAM_PARTS:
        (gfxstream / "third_party" / part).mkdir(parents=True)
        (gfxstream / "third_party" / part / "LICENSE").write_text(part, encoding="utf-8")
    (r8brain / "LICENSE").write_text("r8brain text", encoding="utf-8")
    args = SimpleNamespace(crosvm_source=crosvm, gfxstream_source=gfxstream, r8brain=r8brain)
    out = tmp_path / "pack"
    build_pack.copy_licenses(args, out)
    texts = {path.relative_to(out / "third-party").as_posix(): path.read_text(encoding="utf-8")
             for path in (out / "third-party").rglob("*") if path.is_file()}
    assert texts["crosvm/LICENSE"] == "crosvm text" and texts["r8brain/LICENSE"] == "r8brain text"
    assert texts["gfxstream/LICENSE"] == "gfxstream text" and texts["gfxstream/glm/LICENSE"] == "glm"
    assert not any(name.startswith("vc-runtime") for name in texts)       # Microsoft's runtime is not in the pack


def test_no_microsoft_text_goes_into_the_pack(tmp_path):
    args = SimpleNamespace(crosvm_source=None, gfxstream_source=None, r8brain=None)
    build_pack.copy_licenses(args, tmp_path / "pack")
    assert not (tmp_path / "pack" / "third-party" / "vc-runtime").exists()
    assert not any("Microsoft" in entry["spdx"] or "VC" in entry["spdx"] for entry in build_pack.LICENSES)


def test_a_missing_licence_source_stops_the_build(tmp_path):
    args = SimpleNamespace(crosvm_source=tmp_path / "nowhere", gfxstream_source=None, r8brain=None)
    try:
        build_pack.copy_licenses(args, tmp_path / "pack")
    except SystemExit as error:
        assert "missing licence text" in str(error)
    else:
        raise AssertionError("a missing licence text was accepted")
