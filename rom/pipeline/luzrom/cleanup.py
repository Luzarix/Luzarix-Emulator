# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What of the source image the board leaves out (`rom/overlay/cleanup.json`): test, developer and
demo apps of AOSP / Cuttlefish, and files that work against the board. Each listed folder or file is removed from its
partition tree; the partition check accepts the paths removed (`Removed`)."""

from __future__ import annotations

import json
import os
import shutil
from pathlib import Path

LIST = Path(__file__).resolve().parents[2] / "overlay" / "cleanup.json"
# Partition names of cleanup.json → logical partitions of the image.
PARTITIONS = {"product": "product_a", "system": "system_a", "system_ext": "system_ext_a"}


class Removed(str):
    """A path (from the partition root, "/…") the overlay removed on purpose."""


def listed(partition: str, listing: Path = LIST) -> list[dict]:
    """The `remove` entries of a logical partition (`product_a`, …)."""
    data = json.loads(listing.read_text(encoding="utf-8"))
    return [entry for entry in data["remove"] if PARTITIONS.get(entry["partition"]) == partition]


def remove(tree: Path, partition: str, listing: Path = LIST) -> list[Removed]:
    """Removes what is listed from `tree`; returns every path removed. A listed path the source image does not
    have is an error: the list is checked against what it was made for."""
    removed: list[Removed] = []
    for entry in listed(partition, listing):
        relative = entry["path"].strip("/")
        if ".." in Path(relative).parts:
            raise ValueError(f"cleanup.json: {relative} leaves the partition")
        target = tree / relative
        if not target.exists():
            raise FileNotFoundError(f"cleanup.json: {partition} has no {relative}")
        removed.append(Removed("/" + relative))
        if target.is_file():
            target.unlink()
            continue
        for directory, dirs, files in os.walk(target):
            for name in [*dirs, *files]:
                removed.append(Removed("/" + (Path(directory) / name).relative_to(tree).as_posix()))
        shutil.rmtree(target)
    return removed
