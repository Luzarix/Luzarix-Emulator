# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Licence headers (ADR 0010): every file of the repository names its licence, in the file itself or in `REUSE.toml`.

    python ci/spdx.py          # check: lists the files without a licence or with another than `REUSE.toml` says
    python ci/spdx.py --add    # writes the default header into the files that have none and take a comment

A header is two comment lines at the top (after a shebang, an encoding line, an XML declaration or a doctype):

    Copyright 2026 The Luzarix Authors
    SPDX-License-Identifier: Apache-2.0

Files that cannot carry a comment (JSON, lock files, snapshots, images, patches) and third-party files are annotated in
`REUSE.toml` (the REUSE specification's format; the last annotation that matches a path wins). The licence of a path
there wins over the default, Apache-2.0; a header in the file must agree with it. Every licence used needs its text in `LICENSES/<id>.txt`; `LICENSE` is the Apache text.
Usage: python ci/spdx.py [--add]   (exit code 1 when a file has no licence or a licence without its text)
"""

from __future__ import annotations

import re
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_LICENSE = "Apache-2.0"
DEFAULT_HOLDER = "2026 The Luzarix Authors"
EXEMPT = ("LICENSE", "LICENSES/")             # the licence texts themselves

SLASH, HASH = ("// ", ""), ("# ", "")
STYLES = {
    ".rs": SLASH, ".ts": SLASH, ".tsx": SLASH, ".java": SLASH, ".h": SLASH, ".c": SLASH, ".cc": SLASH, ".cpp": SLASH, ".mjs": SLASH,
    ".py": HASH, ".sh": HASH, ".ps1": HASH, ".toml": HASH, ".yml": HASH, ".yaml": HASH, ".rc": HASH, ".wrap": HASH,
    ".fragment": HASH, ".cmake": HASH, ".build": HASH, ".conf": SLASH, ".cil": (";; ", ""),
    ".xml": ("<!-- ", " -->"), ".html": ("<!-- ", " -->"), ".css": ("/* ", " */"),
}
STYLES_BY_NAME = {"product_file_contexts": HASH}
CODING = re.compile(r"^#.*coding[:=]")          # a Python encoding line: first or second line of the file
DECLARATIONS = ("<?xml", "<!doctype")           # an XML declaration, an HTML doctype
IDENTIFIER = re.compile(r"^\s*(?://|#|;+|/\*|\*|<!--)\s*SPDX-License-Identifier:\s*([^\s*]+)", re.MULTILINE)


@dataclass(frozen=True)
class Annotation:
    patterns: tuple[re.Pattern, ...]
    license: str
    holder: str


def glob_regex(pattern: str) -> re.Pattern:
    """REUSE globs: `*` any characters but `/`, `**` any characters."""
    out, at = [], 0
    while at < len(pattern):
        if pattern.startswith("**/", at):
            out.append("(?:.*/)?")
            at += 3
        elif pattern.startswith("**", at):
            out.append(".*")
            at += 2
        elif pattern[at] == "*":
            out.append("[^/]*")
            at += 1
        else:
            out.append(re.escape(pattern[at]))
            at += 1
    return re.compile("".join(out) + r"\Z")


def load_annotations(repo: Path) -> list[Annotation]:
    data = tomllib.loads((repo / "REUSE.toml").read_text(encoding="utf-8"))
    found = []
    for entry in data.get("annotations", []):
        paths = [entry["path"]] if isinstance(entry["path"], str) else entry["path"]
        found.append(Annotation(tuple(glob_regex(p) for p in paths), entry["SPDX-License-Identifier"],
                                entry["SPDX-FileCopyrightText"]))
    return found


def annotation_for(relative: str, annotations: list[Annotation]) -> Annotation | None:
    """The last annotation whose patterns match the path."""
    matching = [a for a in annotations if any(p.match(relative) for p in a.patterns)]
    return matching[-1] if matching else None


def tracked(repo: Path) -> list[str]:
    """Tracked files and new files that git does not ignore."""
    out = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"], cwd=repo,
                         check=True, capture_output=True).stdout
    return sorted({name for name in out.decode("utf-8").split("\0") if name and (repo / name).is_file()})


def style_of(relative: str) -> tuple[str, str] | None:
    path = Path(relative)
    return STYLES_BY_NAME.get(path.name) or STYLES.get(path.suffix.lower())


def licence_in(text: str) -> str | None:
    """The identifier in a header comment among the first lines."""
    found = IDENTIFIER.search("\n".join(text.splitlines()[:20]))
    return found.group(1) if found else None


def header(style: tuple[str, str], holder: str, license: str) -> list[str]:
    prefix, suffix = style
    return [f"{prefix}Copyright {holder}{suffix}", f"{prefix}SPDX-License-Identifier: {license}{suffix}"]


def insertion_point(lines: list[str]) -> int:
    """The index of the first line a header may take: after a shebang, an encoding line, a declaration, a doctype."""
    at = 1 if lines and lines[0].startswith("#!") else 0
    if at < len(lines) and at < 2 and CODING.match(lines[at]):
        at += 1
    while at < len(lines) and lines[at].lower().startswith(DECLARATIONS):
        at += 1
    return at


def with_header(text: str, style: tuple[str, str], holder: str, license: str) -> str:
    """`text` with the header in the right place, in the file's own line ending."""
    bom = "\ufeff" if text.startswith("\ufeff") else ""
    newline = "\r\n" if "\r\n" in text else "\n"
    lines = text[len(bom):].split(newline)
    at = insertion_point(lines)
    return bom + newline.join(lines[:at] + header(style, holder, license) + lines[at:])


def read_text(path: Path) -> str | None:
    try:
        return path.read_bytes().decode("utf-8")
    except UnicodeDecodeError:
        return None


def check(repo: Path, add: bool = False) -> list[str]:
    annotations = load_annotations(repo)
    problems, used = [], set()
    for relative in tracked(repo):
        if relative == "LICENSE" or relative.startswith(EXEMPT[1]):
            continue
        note = annotation_for(relative, annotations)
        text = read_text(repo / relative)
        found = licence_in(text) if text is not None else None
        style = style_of(relative)
        if found:
            used.add(found)
            if note and note.license != found:
                problems.append(f"{relative}: the header says {found}, REUSE.toml says {note.license}")
        elif note:
            used.update(note.license.split(" AND "))
        elif style and text is not None:
            if add:
                (repo / relative).write_bytes(with_header(text, style, DEFAULT_HOLDER, DEFAULT_LICENSE).encode("utf-8"))
                used.add(DEFAULT_LICENSE)
            else:
                problems.append(f"{relative}: no licence header (python ci/spdx.py --add)")
        else:
            problems.append(f"{relative}: no licence, and it cannot take a header: annotate it in REUSE.toml")
    for license in sorted(used):
        if not (repo / "LICENSES" / f"{license}.txt").is_file():
            problems.append(f"LICENSES/{license}.txt: the text of {license}, which files use, is missing")
    apache, root = repo / "LICENSES" / "Apache-2.0.txt", repo / "LICENSE"
    if not root.is_file() or not apache.is_file() or root.read_bytes() != apache.read_bytes():
        problems.append("LICENSE: must be the Apache-2.0 text, the same as LICENSES/Apache-2.0.txt")
    return problems


def main(argv: list[str]) -> int:
    problems = check(REPO, add="--add" in argv)
    for problem in problems:
        print(problem)
    print(f"licence headers: {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
