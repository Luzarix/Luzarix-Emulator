# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The board's own apps in the product partition (`rom/packages/luzarix-ime`: the input method).

Each APK of the set goes to `/product/priv-app/<name>/<name>.apk`: privileged by its place (SELinux domain
`priv_app`), with no privileged permission, so no allowlist entry is needed.
"""

from __future__ import annotations

import json
from pathlib import Path

from luzrom import overlay

PRODUCT_DIR = "priv-app"
CATALOG = "apps.json"


def catalog(folder: Path) -> dict:
    """The set's catalog (`apps.json`); checks that every listed APK is there."""
    data = json.loads((folder / CATALOG).read_text(encoding="utf-8"))
    missing = [name for name in data["files"] if not (folder / name).is_file()]
    if missing or not data["files"]:
        raise ValueError(f"app set {folder}: incomplete (missing {missing[:3]})")
    return data


def add(tree: Path, folder: Path) -> list[str]:
    """Copies the apps into a product partition tree; returns the added paths."""
    data = catalog(folder)
    added = [] if (tree / PRODUCT_DIR).is_dir() else [overlay.add_dir(tree, PRODUCT_DIR)]
    for name in sorted(data["files"]):
        stem = Path(name).stem
        added.append(overlay.add_dir(tree, f"{PRODUCT_DIR}/{stem}"))
        added.append(overlay.add_file(folder / name, tree, f"{PRODUCT_DIR}/{stem}/{name}"))
    return added
