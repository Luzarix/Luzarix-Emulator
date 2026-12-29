# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Folders and the name of the building computer inside released programs: none may be there (ADR 0025).

Compilers keep the names of source files (`__FILE__`, panic locations, PDB paths), a kernel `user@computer`. The recipes
cut them off; this is the check of the result, used by the installer's build and by `make_assets.py pack`.
"""

from __future__ import annotations

import os
import platform
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools"))
from devroot import dev_path  # noqa: E402

PROGRAMS = (".exe", ".dll")
KERNEL = "kernel"


def cargo_home() -> Path:
    return Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")


def local_folders(*more: Path) -> list[Path]:
    """Folders of this computer that no released program may name."""
    return list(dict.fromkeys((REPO, Path.home(), dev_path(), cargo_home(), *more)))


def folders_named_in(program: Path, folders: list[Path]) -> list[str]:
    """The `folders` that `program` still names (as bytes or as UTF-16), the dev root's namesakes on other
    drives and `@<this computer>`."""
    data = program.read_bytes().lower().replace(b"\\", b"/")
    texts = [re.sub(rb"/+", b"/", data), re.sub(rb"(?:/\0)+", b"/\0", data)]
    names = {folder.as_posix(): folder.as_posix().lower() for folder in folders}
    names[f"<drive>:/{dev_path().name}"] = f":/{dev_path().name.lower()}/"
    names[f"@{platform.node()}"] = f"@{platform.node().lower()}"
    return [shown for shown, name in names.items()
            if name.encode() in texts[0] or name.encode("utf-16-le") in texts[1]]


def programs_in(folder: Path) -> list[Path]:
    """The programs of a pack; of an image, its kernel."""
    return sorted(path for path in folder.rglob("*") if path.suffix.lower() in PROGRAMS or path.name == KERNEL)


def scan(programs: list[Path], folders: list[Path], strict: bool) -> None:
    """Names every folder of this computer left in `programs`; with `strict` any of them ends the run."""
    level = "ERROR" if strict else "WARNING"
    named = 0
    for program in programs:
        for folder in folders_named_in(program, folders):
            print(f"{level}: {program.name} names this computer: {folder}")
            named += 1
    if strict and named:
        raise SystemExit(f"{named} name(s) of this computer in the programs: not fit for a release")
