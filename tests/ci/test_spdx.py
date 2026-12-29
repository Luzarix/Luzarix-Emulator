# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Tests of ci/spdx.py: where a header goes, which licence a path has, and what the check names."""

import subprocess
from pathlib import Path

import spdx

STYLE_SLASH = spdx.STYLES[".rs"]
STYLE_HASH = spdx.STYLES[".py"]
APACHE = "Apache-2.0"
HOLDER = "2026 The Luzarix Authors"


def test_a_header_goes_after_what_must_stay_first():
    py = spdx.with_header('#!/usr/bin/env python\n# -*- coding: utf-8 -*-\n"""Doc."""\n', STYLE_HASH, HOLDER, APACHE)
    assert py.splitlines()[:5] == ["#!/usr/bin/env python", "# -*- coding: utf-8 -*-",
                                   "# Copyright 2026 The Luzarix Authors", "# SPDX-License-Identifier: Apache-2.0",
                                   '"""Doc."""']
    xml = spdx.with_header('<?xml version="1.0"?>\n<root/>\n', spdx.STYLES[".xml"], HOLDER, APACHE)
    assert xml.splitlines() == ['<?xml version="1.0"?>', "<!-- Copyright 2026 The Luzarix Authors -->",
                                "<!-- SPDX-License-Identifier: Apache-2.0 -->", "<root/>"]
    rust = spdx.with_header("//! Doc.\nfn main() {}\n", STYLE_SLASH, HOLDER, APACHE)
    assert rust.startswith("// Copyright 2026 The Luzarix Authors\n// SPDX-License-Identifier: Apache-2.0\n//! Doc.")


def test_a_header_keeps_the_line_ending_and_the_bom():
    text = spdx.with_header("﻿Write-Host 1\r\nWrite-Host 2\r\n", STYLE_HASH, HOLDER, APACHE)
    assert text.startswith("﻿# Copyright 2026 The Luzarix Authors\r\n# SPDX-License-Identifier: Apache-2.0\r\n")
    assert "\n" not in text.replace("\r\n", "")


def test_globs_follow_the_reuse_rules():
    assert spdx.glob_regex("**/*.json").match("a/b/c.json") and spdx.glob_regex("**/*.json").match("c.json")
    assert not spdx.glob_regex("*.json").match("a/c.json")
    assert spdx.glob_regex("host/crosvm/patches/**").match("host/crosvm/patches/0001-x.patch")


def repository(tmp_path: Path, files: dict[str, str], reuse: str) -> Path:
    subprocess.run(["git", "init", "-q"], cwd=tmp_path, check=True)
    for name, text in {**files, "REUSE.toml": reuse}.items():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(text, encoding="utf-8")
    licenses = tmp_path / "LICENSES"
    licenses.mkdir(exist_ok=True)
    for name in (APACHE, "BSD-3-Clause"):
        (licenses / f"{name}.txt").write_text(name, encoding="utf-8")
    (tmp_path / "LICENSE").write_text(APACHE, encoding="utf-8")
    return tmp_path


REUSE = """version = 1
[[annotations]]
path = ["**/*.json", "REUSE.toml"]
precedence = "override"
SPDX-FileCopyrightText = "2026 The Luzarix Authors"
SPDX-License-Identifier = "Apache-2.0"

[[annotations]]
path = "patches/**"
precedence = "override"
SPDX-FileCopyrightText = "2026 The Luzarix Authors"
SPDX-License-Identifier = "BSD-3-Clause"
"""


def test_the_check_names_files_without_a_licence_and_add_fixes_them(tmp_path):
    repo = repository(tmp_path, {"a.rs": "fn main() {}\n", "data.json": "{}\n", "patches/0001.patch": "diff\n",
                                 "blob.bin": "x"}, REUSE)
    problems = spdx.check(repo)
    assert problems == ["a.rs: no licence header (python ci/spdx.py --add)",
                        "blob.bin: no licence, and it cannot take a header: annotate it in REUSE.toml"]
    (repo / "blob.bin").unlink()
    assert spdx.check(repo, add=True) == []
    assert (repo / "a.rs").read_text(encoding="utf-8").startswith("// Copyright 2026 The Luzarix Authors\n")
    assert spdx.check(repo) == []


def test_a_header_that_disagrees_with_reuse_toml_and_a_missing_text_are_named(tmp_path):
    repo = repository(tmp_path, {"patches/mod.rs": "// SPDX-License-Identifier: Apache-2.0\nfn main() {}\n",
                                 "b.rs": "// SPDX-License-Identifier: MIT\nfn main() {}\n"}, REUSE)
    assert spdx.check(repo) == [
        "patches/mod.rs: the header says Apache-2.0, REUSE.toml says BSD-3-Clause",
        "LICENSES/MIT.txt: the text of MIT, which files use, is missing",
    ]
    (repo / "LICENSE").write_text("another", encoding="utf-8")
    assert spdx.check(repo)[-1].startswith("LICENSE: must be the Apache-2.0 text")


def test_a_file_under_two_licences_needs_the_text_of_both(tmp_path):
    repo = repository(tmp_path, {"patches/0001.patch": "diff"}, REUSE.replace('"BSD-3-Clause"', '"BSD-3-Clause AND MIT"'))
    assert spdx.check(repo) == ["LICENSES/MIT.txt: the text of MIT, which files use, is missing"]


def test_this_repository_has_a_licence_for_every_file():
    assert spdx.check(spdx.REPO) == []
