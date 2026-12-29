# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The brand wallpapers in the product partition (owner request 2026-12-02: every device starts with one).

Android's default wallpaper by device colour: when no wallpaper is set, `WallpaperManager` shows
`/product/wallpaper/image/default_wallpaper_<ro.boot.hardware.color>` (before the framework's own
default). The image carries every variant at every size (`rom/packages/luzarix-wallpapers`); the host
gives each device its colour through bootconfig (`luz-device`, `wallpaper.rs`), so devices differ and no frame is
drawn by a wallpaper service.
"""

from __future__ import annotations

import json
import shutil
from pathlib import Path

from luzrom import overlay

PRODUCT_DIR = "wallpaper/image"           # inside the product partition
CATALOG = "wallpapers.json"               # next to the files, and in the image folder for the host
FILE_PREFIX = "default_wallpaper_"


def catalog(folder: Path) -> dict:
    """The set's catalog (`wallpapers.json`); checks that every listed file is there."""
    data = json.loads((folder / CATALOG).read_text(encoding="utf-8"))
    missing = [name for name in data["files"] if not (folder / "image" / name).is_file()]
    if missing or not data["variants"] or not data["sizes"]:
        raise ValueError(f"wallpaper set {folder}: incomplete (missing {missing[:3]})")
    return data


def add(tree: Path, folder: Path) -> list[str]:
    """Copies the set into a product partition tree; returns the added paths."""
    data = catalog(folder)
    added = []
    for part in ("wallpaper", PRODUCT_DIR):
        if not (tree / part).is_dir():
            added.append(overlay.add_dir(tree, part))
    for name in sorted(data["files"]):
        added.append(overlay.add_file(folder / "image" / name, tree, f"{PRODUCT_DIR}/{name}"))
    return added


def publish_catalog(folder: Path, image_out: Path) -> dict:
    """Writes the catalog next to the image (`<image>/wallpapers.json`), for the host's choice."""
    data = catalog(folder)
    shutil.copyfile(folder / CATALOG, image_out / CATALOG)
    return {"variants": data["variants"], "sizes": data["sizes"], "files": len(data["files"])}
