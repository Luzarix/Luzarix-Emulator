# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What the pipeline adds to an extracted partition tree (stage A3).

Owners and modes follow the AOSP defaults (`system/core/libcutils/fs_config.cpp`): files under a
partition's `bin` (`system/bin` on system) are root:shell 0755, other files root:root 0644, directories
root:shell 0755 under `bin` and root:root 0755 elsewhere. Labels come from `file_contexts` at the rebuild.
"""

from __future__ import annotations

import os
import re
import shutil
from pathlib import Path

AID_ROOT, AID_SHELL = 0, 2000

# Digitalis bundle integration (its `digitalis-prebuilts.mk`, PRODUCT_SYSTEM_PROPERTIES).
DIGITALIS_RUNNER = "/system/bin/berberis_program_runner_binfmt_misc_arm64"
BINFMT_WRAPPER = "system/bin/luzarix-binfmt-arm64"   # rom/packages/luzarix-binfmt
DIGITALIS_PROPS = {
    "ro.dalvik.vm.native.bridge": "libberberis_arm64.so",
    "ro.dalvik.vm.isa.arm64": "x86_64",
    "ro.enable.native.bridge.exec": "1",
}


def _owner_mode(rel: str, is_dir: bool) -> tuple[int, int, int]:
    in_bin = any(rel == top or rel.startswith(top + "/") for top in ("bin", "system/bin"))
    gid = AID_SHELL if in_bin else AID_ROOT
    if is_dir:
        return AID_ROOT, gid, 0o755
    return AID_ROOT, gid, 0o755 if in_bin else 0o644


def add_tree(source_root: Path, tree: Path, top: str) -> list[str]:
    """Copies `source_root/top` into `tree/top` (both partition-rooted); returns the added paths."""
    added: list[str] = []
    for directory, dirs, files in os.walk(source_root / top):
        rel_dir = Path(directory).relative_to(source_root).as_posix()
        for name in sorted(dirs) + sorted(files):
            rel = f"{rel_dir}/{name}"
            target = tree / rel
            is_dir = (Path(directory) / name).is_dir()
            if is_dir:
                if target.exists():
                    continue
                target.mkdir()
            else:
                if target.exists():
                    raise FileExistsError(f"overlay would replace /{rel}")
                shutil.copyfile(Path(directory) / name, target)
            uid, gid, mode = _owner_mode(rel, is_dir)
            os.chown(target, uid, gid)
            os.chmod(target, mode)
            added.append("/" + rel)
    return added


def add_dir(tree: Path, rel: str) -> str:
    """Creates the directory `tree/rel` (its parent must exist); returns "/rel"."""
    target = tree / rel
    if target.exists():
        raise FileExistsError(f"overlay would replace /{rel}")
    target.mkdir()
    uid, gid, mode = _owner_mode(rel, True)
    os.chown(target, uid, gid)
    os.chmod(target, mode)
    return "/" + rel


def add_file(source: Path, tree: Path, rel: str) -> str:
    """Copies one file to `tree/rel` (its directory must exist); returns "/rel"."""
    target = tree / rel
    if target.exists():
        raise FileExistsError(f"overlay would replace /{rel}")
    shutil.copyfile(source, target)
    uid, gid, mode = _owner_mode(rel, False)
    os.chown(target, uid, gid)
    os.chmod(target, mode)
    return "/" + rel


def add_text(text: str, tree: Path, rel: str) -> str:
    """Writes one file the pipeline makes itself to `tree/rel` (its directory must exist); returns "/rel"."""
    target = tree / rel
    if target.exists():
        raise FileExistsError(f"overlay would replace /{rel}")
    target.write_text(text, encoding="utf-8", newline="\n")
    uid, gid, mode = _owner_mode(rel, False)
    os.chown(target, uid, gid)
    os.chmod(target, mode)
    return "/" + rel


def append_tree(source_root: Path, tree: Path) -> list[str]:
    """Appends every file of `source_root` to the existing file at the same path in `tree`
    (owner and mode kept); returns the changed paths."""
    changed: list[str] = []
    for directory, _, files in os.walk(source_root):
        for name in sorted(files):
            rel = (Path(directory) / name).relative_to(source_root).as_posix()
            target = tree / rel
            if not target.is_file():
                raise FileNotFoundError(f"nothing to append to at /{rel}")
            text = target.read_text(encoding="utf-8")
            addition = (Path(directory) / name).read_text(encoding="utf-8")
            separator = "" if not text or text.endswith("\n") else "\n"
            with target.open("a", encoding="utf-8", newline="\n") as out:
                out.write(separator + addition)
            changed.append("/" + rel)
    return changed


def set_props(build_prop: Path, props: dict[str, str]) -> None:
    """Sets `key=value` lines: replaces an existing definition, appends the rest under a header."""
    lines = build_prop.read_text(encoding="utf-8").splitlines()
    pending = dict(props)
    for index, line in enumerate(lines):
        match = re.match(r"^([^#=\s][^=]*)=(.*)$", line)
        if match and match.group(1) in pending:
            lines[index] = f"{match.group(1)}={pending.pop(match.group(1))}"
    if pending:
        lines += ["", "# Luzarix image pipeline", *[f"{key}={value}" for key, value in pending.items()]]
    stat = build_prop.stat()
    build_prop.write_text("\n".join(lines) + "\n", encoding="utf-8")
    os.chown(build_prop, stat.st_uid, stat.st_gid)
    os.chmod(build_prop, stat.st_mode & 0o7777)


def digitalis(tree: Path, bundle: Path, binfmt_wrapper: Path) -> list[str]:
    """Digitalis native bridge into an extracted system tree (`bundle` = `digitalis-prebuilts`).

    The arm64 binfmt_misc entries start `luzarix-binfmt-arm64`, which hands the Digitalis runner a
    program path it can resolve (its own runner fails on programs started by name through PATH).
    """
    added = add_tree(bundle, tree, "system")
    added.append(add_file(binfmt_wrapper, tree, BINFMT_WRAPPER))
    for name in ("arm64_exe", "arm64_dyn"):
        entry = tree / "system" / "etc" / "binfmt_misc" / name
        text = entry.read_text(encoding="utf-8")
        if DIGITALIS_RUNNER not in text:
            raise ValueError(f"{name}: the Digitalis runner is not its interpreter")
        entry.write_text(text.replace(DIGITALIS_RUNNER, "/" + BINFMT_WRAPPER), encoding="utf-8")
    set_props(tree / "system" / "build.prop", DIGITALIS_PROPS)
    return added
