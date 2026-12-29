# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The brand wallpaper set of the image (rom/pipeline/luzrom/wallpaper.py): catalog, partition files, host catalog."""

import json
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import overlay, wallpaper  # noqa: E402


def wallpaper_set(tmp_path: Path, names=("default_wallpaper_aurora_720x1280", "default_wallpaper_flow_720x1280")) -> Path:
    folder = tmp_path / "set"
    (folder / "image").mkdir(parents=True)
    for name in names:
        (folder / "image" / name).write_bytes(b"RIFF....WEBP")
    catalog = {"luz_wallpapers": 1, "format": "webp", "variants": ["aurora", "flow"], "sizes": [[720, 1280]],
               "files": {name: "0" * 64 for name in names}}
    (folder / "wallpapers.json").write_text(json.dumps(catalog), encoding="utf-8")
    return folder


def test_set_goes_to_the_product_partition(tmp_path, monkeypatch):
    monkeypatch.setattr(overlay.os, "chown", lambda *args: None, raising=False)
    tree = tmp_path / "product"
    tree.mkdir()
    added = wallpaper.add(tree, wallpaper_set(tmp_path))
    assert added[:2] == ["/wallpaper", "/wallpaper/image"]
    assert "/wallpaper/image/default_wallpaper_flow_720x1280" in added
    assert (tree / "wallpaper" / "image" / "default_wallpaper_aurora_720x1280").read_bytes().startswith(b"RIFF")


def test_catalog_for_the_host(tmp_path):
    out = tmp_path / "image"
    out.mkdir()
    summary = wallpaper.publish_catalog(wallpaper_set(tmp_path), out)
    assert summary == {"variants": ["aurora", "flow"], "sizes": [[720, 1280]], "files": 2}
    assert json.loads((out / "wallpapers.json").read_text(encoding="utf-8"))["variants"] == ["aurora", "flow"]


def test_incomplete_set_is_refused(tmp_path):
    folder = wallpaper_set(tmp_path)
    (folder / "image" / "default_wallpaper_flow_720x1280").unlink()
    with pytest.raises(ValueError):
        wallpaper.catalog(folder)
