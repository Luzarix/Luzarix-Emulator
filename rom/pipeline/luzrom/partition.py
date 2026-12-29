# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A logical partition of the image rebuilt (stage A3): extracted, changed, built again with the labels of the
merged `file_contexts`, checked against the original and given a hashtree footer like the original's."""

from __future__ import annotations

import shutil
from pathlib import Path
from typing import Callable

from . import avb, erofs
from .cleanup import Removed

# Partition -> (its mount point, its file_contexts inside the partition). Images are labeled with
# all of them concatenated, as the AOSP build does (later files take precedence).
FILE_CONTEXTS = {
    "system_a": ("/", "system/etc/selinux/plat_file_contexts"),
    "system_ext_a": ("/system_ext", "etc/selinux/system_ext_file_contexts"),
    "product_a": ("/product", "etc/selinux/product_file_contexts"),
    "vendor_a": ("/vendor", "etc/selinux/vendor_file_contexts"),
}
# Partitions labeled by the same files that bring none of their own (plat_file_contexts covers them).
MOUNT_POINTS = {name: point for name, (point, _) in FILE_CONTEXTS.items()} | {
    "system_dlkm_a": "/system_dlkm", "vendor_dlkm_a": "/vendor_dlkm", "odm_a": "/odm"}

PACKED_APPS = "product_a"                 # the browser and the WebView: a third of the image, half of it when compressed
Overlay = Callable[[Path], list]


def merged_file_contexts(images: dict[str, Path], work: Path, appended: list[Path]) -> Path:
    """The file_contexts of system, system_ext, product and vendor (original images) and `appended`, concatenated."""
    merged = work / "file_contexts"
    parts = []
    for name, (_, contexts) in FILE_CONTEXTS.items():
        fs = work / f"{name}.contexts.fs"
        shutil.copyfile(images[name], fs)
        avb.erase_footer(fs)
        with erofs.mounted(fs, work / "mnt-contexts") as root:
            parts.append((root / contexts).read_text(encoding="utf-8"))
        fs.unlink()
    parts += [path.read_text(encoding="utf-8") for path in appended]
    merged.write_text("\n".join(parts), encoding="utf-8")
    return merged


def rebuild(name: str, original: Path, work: Path, apply: Overlay, contexts: Path) -> tuple[Path, dict]:
    """Extract → overlay → mkfs.erofs → check attributes → hashtree footer like the original's."""
    info = avb.info(original)
    if len(info.hashtrees) != 1:
        raise RuntimeError(f"{name}: expected one hashtree descriptor")
    fs = work / f"{name}.fs"
    shutil.copyfile(original, fs)
    avb.erase_footer(fs)
    image_uuid = erofs.uuid(fs)
    with erofs.mounted(fs, work / "mnt-original") as root:
        before = erofs.attributes(root)
    tree = work / "tree"
    shutil.rmtree(tree, ignore_errors=True)
    erofs.extract(fs, tree)
    erofs.restore(tree, before)
    changes = apply(tree)
    removed = {path for path in changes if isinstance(path, Removed)}
    added = [path for path in changes if not isinstance(path, Removed)]

    rebuilt = work / f"{name}.new.img"
    rebuilt.unlink(missing_ok=True)
    erofs.build(tree, rebuilt, contexts, image_uuid, MOUNT_POINTS[name], packed_apps=name == PACKED_APPS)
    with erofs.mounted(rebuilt, work / "mnt-rebuilt") as root:
        after = erofs.attributes(root)
    problems = erofs.compare(before, after, set(added), removed)
    if problems:
        raise RuntimeError(f"{name} attributes differ from the original:\n  " + "\n  ".join(problems[:40]))
    new_labels = {path: after[path][0] for path in added}
    unlabeled = [path for path, label in new_labels.items() if not label]
    if unlabeled:
        raise RuntimeError(f"{name}: unlabeled new paths {unlabeled[:10]}")
    avb.add_hashtree_footer(rebuilt, info.hashtrees[0], info.props)
    shutil.rmtree(tree)
    fs.unlink()
    return rebuilt, {"added": len(added), "removed": len(removed), "labels": sorted(set(new_labels.values())),
                     "checked_paths": len(before)}
