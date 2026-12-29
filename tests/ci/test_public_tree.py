# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The public-tree check (ci/public_tree.py, ADR 0025)."""

import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "ci"))

import public_tree  # noqa: E402


def rules(line: str) -> list[str]:
    return [rule for rule, _ in public_tree.line_findings(line)]


@pytest.mark.parametrize("line", [
    "Graphics path of the guest (plan §5.3).",
    "the board's input method (plan 7.6)",
    "see the private plan section 13.4",
    "read STATE.md first",
    "the stage file stages/A4.md",
    "notes in some-progress/facts.md",
    "sys.path.insert(0, str(REPO.parent / '01.02.2026'))",
    "mirrors `Luzarix (Frontend Site)/globals.css`",
    "the engine's modules/mobile/devices code",
    "the internal EMULATOR_PLAN document",
])
def test_links_to_private_documents_are_found(line):
    assert rules(line) == ["private link"]


@pytest.mark.parametrize("line", [
    'AAPT2 = Path("C:/SomeDev/tools/aapt2.exe")',
    r"$env:PROTOC = 'H:\Build\protoc.exe'",
    "MIRROR=/mnt/c/dev/mirror",
    "SRC=/home/alice/src",
])
def test_machine_paths_are_found(line):
    assert rules(line) == ["machine path"]


@pytest.mark.parametrize("line", [
    "images import C:/images/my-build --id my-build",
    '"data_dir": "D:/data"',
    r"./build.ps1 -Source D:\work\gfxstream -Llvm 'C:\Program Files\LLVM\bin'",
    "problems(folder, system=Path('C:/Windows/System32'))",
    r"C:\Users\user\Downloads\gapps.zip",
    "raise RuntimeError(\"kernel modules differ from the image's:\\n  \")",
    'url = "%s://%s" % (scheme, host)',
    "DEV=${LUZARIX_DEV_ROOT:-$HOME/LuzarixDev}",
])
def test_generic_paths_pass(line):
    assert rules(line) == []


def test_addresses():
    assert rules("Author: Jane Doe <jane.doe@mail.org>") == ["e-mail address"]
    assert rules("From: The Luzarix Authors <noreply@luzarix.invalid>") == []
    assert rules("Co-Authored-By: Jane Doe <noreply@mail.org>") == ["e-mail address"]
    assert rules("socks5://user:secret@proxy.example:1080") == []
    assert rules('"icon": "icons/128x128@2x.png"') == []


def test_private_keys_and_the_allow_mark():
    marker = "-----BEGIN " + "PRIVATE KEY-----"
    assert rules(f'KEY = "{marker}"') == ["private key"]
    assert rules(f'KEY = "{marker}"   // public-tree: allow (a marker)') == []


def test_the_tree_is_clean():
    assert public_tree.main([]) == 0
