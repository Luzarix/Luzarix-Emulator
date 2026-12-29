# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""EROFS partitions: extract, rebuild, compare labels (Linux, root; WSL distribution `LuzarixBuild`).

The kernel of WSL refuses `security.selinux` xattrs on its own filesystems, so a tree extracted
there carries owners, modes and file capabilities but no labels. The rebuild labels every file from
the image's `file_contexts` (as the AOSP build does), and `attributes` / `compare` check the result
against the original mounted read-only.
"""

from __future__ import annotations

import os
import stat
import subprocess
from contextlib import contextmanager
from pathlib import Path
from typing import Iterator

FSCK = Path(os.environ.get("LUZ_FSCK_EROFS", "/opt/cvd-host/bin/fsck.erofs"))   # 1.8.3: extracts xattrs
MKFS = Path(os.environ.get("LUZ_MKFS_EROFS", "/usr/bin/mkfs.erofs"))
SELINUX, CAPABILITY = "security.selinux", "security.capability"
AOSP_TIMESTAMP = 1230768000   # 2009-01-01, the fixed time of AOSP images
# As phones have it. The rest stays plain: the computer reads files of an image without mounting it (`luz-images`).
PACKED_CLUSTER = 65536
PACKED_FILES = f"{PACKED_CLUSTER} ^app/\n{PACKED_CLUSTER} ^priv-app/\n0 .*\n"      # the first match counts; 0: plain


def _run(*args: str) -> None:
    result = subprocess.run(list(args), capture_output=True, text=True)
    if result.returncode != 0:
        raise RuntimeError(f"{Path(args[0]).name} failed: {(result.stderr or result.stdout).strip()[-2000:]}")


@contextmanager
def mounted(image: Path, mountpoint: Path) -> Iterator[Path]:
    mountpoint.mkdir(parents=True, exist_ok=True)
    _run("mount", "-t", "erofs", "-o", "loop,ro", str(image), str(mountpoint))
    try:
        yield mountpoint
    finally:
        _run("umount", str(mountpoint))


def uuid(image: Path) -> str:
    out = subprocess.run(["dump.erofs", "-s", str(image)], capture_output=True, text=True).stdout
    for line in out.splitlines():
        if line.startswith("Filesystem UUID:"):
            return line.split(":", 1)[1].strip()
    raise RuntimeError(f"no UUID in {image}")


def extract(image: Path, target: Path) -> None:
    """Owners and modes as in the image; xattrs left out (see the module note)."""
    _run(str(FSCK), f"--extract={target}", "--no-xattrs", "--preserve", str(image))


Attributes = tuple  # (label, capability, uid, gid, mode); mode None for symlinks (Linux ignores it)


def attributes(root: Path) -> dict[str, Attributes]:
    """Path (from the partition root) -> SELinux label, file capability, owner and full mode."""
    def read(path: Path) -> Attributes:
        def get(attr: str) -> bytes | None:
            try:
                return os.getxattr(path, attr, follow_symlinks=False)
            except OSError:
                return None
        label = get(SELINUX)
        info = path.lstat()
        mode = None if stat.S_ISLNK(info.st_mode) else stat.S_IMODE(info.st_mode)
        return (label.rstrip(b"\x00").decode() if label else None, get(CAPABILITY), info.st_uid, info.st_gid, mode)

    result = {"/": read(root)}
    for directory, dirs, files in os.walk(root):
        for name in [*dirs, *files]:
            path = Path(directory) / name
            result["/" + path.relative_to(root).as_posix()] = read(path)
    return result


def restore(tree: Path, original: dict[str, Attributes]) -> None:
    """Owners, full modes (set-id bits are lost when an extractor chowns after chmod) and capabilities."""
    for path, (_, capability, uid, gid, mode) in original.items():
        target = tree / path.lstrip("/")
        os.chown(target, uid, gid, follow_symlinks=False)
        if mode is not None:
            os.chmod(target, mode)
        if capability:
            os.setxattr(target, CAPABILITY, capability, follow_symlinks=False)


def build(tree: Path, output: Path, file_contexts: Path, image_uuid: str, mount_point: str = "/", *,
          packed_apps: bool = False) -> None:
    """EROFS like the AOSP one: fixed time, same UUID, labels from `file_contexts`. With `packed_apps` the files of
    `app` and `priv-app` are compressed."""
    packing = []
    if packed_apps:
        hints = output.with_suffix(".hints")
        hints.write_text(PACKED_FILES, encoding="utf-8")
        packing = ["-zlz4hc,9", f"-C{PACKED_CLUSTER}", f"--compress-hints={hints}"]
    _run(str(MKFS), *packing, f"-T{AOSP_TIMESTAMP}", f"-U{image_uuid}", f"--file-contexts={file_contexts}",
         f"--mount-point={mount_point}", str(output), str(tree))


def compare(original: dict, rebuilt: dict, added: set[str], removed: set[str] = frozenset()) -> list[str]:
    """Differences of attributes for paths of the original; paths in `added` are new, those in `removed` gone on
    purpose."""
    problems = [f"missing {path}" for path in original if path not in rebuilt and path not in removed]
    problems += [f"{path}: {original[path]} -> {rebuilt[path]}"
                 for path in original if path in rebuilt and rebuilt[path] != original[path]]
    problems += [f"unexpected {path}" for path in rebuilt if path not in original and path not in added]
    return problems
