# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A public tree (ADR 0025): no links to private documents, machine paths, personal addresses or private keys.

    python ci/public_tree.py            # check the files git tracks plus the new ones it does not ignore
    python ci/public_tree.py FILE...    # check these files only

Prints `file:line: rule: text` for every finding; exit code 1 when there is one. The patterns are generic: they name
no private folder. A line that must keep a match (a parser looking for a key marker) carries `public-tree: allow`.
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
ALLOW_MARK = "public-tree: allow"
SKIP_SUFFIXES = {".png", ".webp", ".ico", ".jpg", ".jpeg", ".gif", ".pdf", ".zip", ".jar", ".dex", ".apk", ".woff",
                 ".woff2", ".ttf", ".otf", ".exe", ".dll", ".lock"}
SKIP_PREFIXES = ("LICENSES/", "tools/release/licence_texts/")   # texts of others, kept as they are
SKIP_FILES = {"LICENSE", "ci/public_tree.py", "tests/ci/test_public_tree.py"}   # the patterns themselves

PRIVATE_LINK = [
    re.compile(r"\bplan\s*§|§\s?\d|\(plan\s|\bplan\s+(?:section|rule)\s+\d|\bplan\s+\d+\.\d+", re.IGNORECASE),
    re.compile(r"-progress/(?:STATE|facts|journal|README|stages)\b|\bprogress files\b|\bSTATE\.md\b|\bstages/[\w.-]+\.md"),
    re.compile(r"\b[A-Z_]+_PLAN\b|\.ru\.md\b"),
    re.compile(r"\b\d{2}\.\d{2}\.\d{4}\b"),                  # a folder named by a dotted date
    re.compile(r"\bLuzarix \([A-Z][A-Za-z ]*\)"),           # a sibling project's folder
    re.compile(r"\bmodules/mobile\b"),
]
DRIVE_PATH = re.compile(r"(?<![A-Za-z0-9%$\\_])[A-Za-z]:[\\/]+[\w.$%~-]{2,}[^\s\"'`)>\]|,;]*")
GENERIC_DRIVE_PATHS = re.compile(
    r"^c:/(?:windows(?:/|$)|program\b)"                     # system folders
    r"|^c:/users/(?:user|иван)/"                            # example profiles
    r"|^[a-z]:/(?:images|data|nothing|no|tmp|work|a|c|d|i|r)(?:/|\.|$)"
    r"|^c:/c\.exe$", re.IGNORECASE)
UNIX_PATH = re.compile(r"/mnt/[a-z]/\S*|/home/(?!user/)[a-z][\w-]*/|(?<![\w.])/[a-z]/LuzarixDev\b")
EMAIL = re.compile(r"[A-Za-z0-9._%+-]+@([A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,})")
GENERIC_DOMAINS = re.compile(r"(?:^|\.)(?:invalid|example|test|localhost|example\.(?:com|org|net))$", re.IGNORECASE)
ASSET_NAME = re.compile(r"@\d+x\.(?:png|webp|jpg)$", re.IGNORECASE)   # icon@2x.png
PRIVATE_KEY = re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")


def tracked_files() -> list[str]:
    out = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"], cwd=REPO,
                         capture_output=True, check=True).stdout.decode("utf-8").split("\0")
    return sorted(name for name in out if name and (REPO / name).is_file())


def skipped(name: str) -> bool:
    return (name in SKIP_FILES or name.startswith(SKIP_PREFIXES) or Path(name).suffix.lower() in SKIP_SUFFIXES
            or "node_modules/" in name)


def line_findings(line: str) -> list[tuple[str, str]]:
    """(rule, matched text) of one line."""
    if ALLOW_MARK in line:
        return []
    found = []
    for pattern in PRIVATE_LINK:
        match = pattern.search(line)
        if match:
            found.append(("private link", match.group(0)))
            break
    for match in DRIVE_PATH.finditer(line):
        path = match.group(0).replace("\\\\", "/").replace("\\", "/").rstrip(".")
        if not GENERIC_DRIVE_PATHS.search(path):
            found.append(("machine path", match.group(0)))
    match = UNIX_PATH.search(line)
    if match:
        found.append(("machine path", match.group(0)))
    for match in EMAIL.finditer(line):
        address = match.group(0)
        if not (GENERIC_DOMAINS.search(match.group(1))
                or ASSET_NAME.search(address)):
            found.append(("e-mail address", address))
    if PRIVATE_KEY.search(line):
        found.append(("private key", "PRIVATE KEY marker"))
    return found


def file_findings(name: str) -> list[str]:
    try:
        text = (REPO / name).read_bytes().decode("utf-8")
    except (UnicodeDecodeError, OSError):
        return []
    out = []
    for number, line in enumerate(text.splitlines(), 1):
        for rule, shown in line_findings(line[:4000]):
            out.append(f"{name}:{number}: {rule}: {shown}")
    return out


def main(argv: list[str]) -> int:
    names = argv or tracked_files()
    findings = [finding for name in names if not skipped(name) for finding in file_findings(name)]
    for finding in findings:
        print(finding)
    if findings:
        print(f"{len(findings)} findings: links to private documents, machine paths or addresses (ADR 0025)")
        return 1
    print(f"public tree: {len(names)} files clean")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
