# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Static resource overlays of the framework in the product partition (`rom/packages/luzarix-overlays`).

Each overlay is enabled on a device only when its boot property matches (`requiredSystemPropertyName`),
so one image serves devices with and without a lock screen or a screen kept on; `luzvm` sets the properties
per device through bootconfig. Android scans `/product/overlay` at boot.

An overlay that names resources of an app by number fits one build of that app: `targets` of the catalog has the
hash of its resource table, and an image with another one is refused.
"""

from __future__ import annotations

import hashlib
import json
import zipfile
from pathlib import Path

from luzrom import erofs, overlay

PRODUCT_DIR = "overlay"
CATALOG = "overlays.json"


def catalog(folder: Path) -> dict:
    """The set's catalog (`overlays.json`); checks that every listed APK is there."""
    data = json.loads((folder / CATALOG).read_text(encoding="utf-8"))
    missing = [name for name in data["files"] if not (folder / name).is_file()]
    if missing or not data["files"]:
        raise ValueError(f"overlay set {folder}: incomplete (missing {missing[:3]})")
    return data


def check_target(file: str, apk: Path, table: str) -> None:
    with zipfile.ZipFile(apk) as archive:
        found = hashlib.sha256(archive.read("resources.arsc")).hexdigest()
    if found != table:
        raise ValueError(f"an overlay was made for another build of {file}: "
                         "renew its target.txt (rom/packages/luzarix-overlays/target_names.py)")


def check_targets(folder: Path, images: dict[str, Path], work: Path) -> None:
    """Every app whose resource numbers an overlay names is the build that they come from (WSL, root)."""
    for file, table in catalog(folder).get("targets", {}).items():
        partition, inside = file.split("/", 1)
        with erofs.mounted(images[f"{partition}_a"], work / f"mnt-target-{partition}") as root:
            check_target(file, root / inside, table)


def add(tree: Path, folder: Path) -> list[str]:
    """Copies the overlays into a product partition tree; returns the added paths."""
    data = catalog(folder)
    added = [] if (tree / PRODUCT_DIR).is_dir() else [overlay.add_dir(tree, PRODUCT_DIR)]
    for name in sorted(data["files"]):
        added.append(overlay.add_file(folder / name, tree, f"{PRODUCT_DIR}/{name}"))
    return added
