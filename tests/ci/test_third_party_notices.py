# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Tests of the third-party notices over made-up packages: what is collected, its texts and what stops the build."""

import json
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools" / "release"))
import notice_licences as licences  # noqa: E402
import third_party_notices as notices  # noqa: E402

POLICY = licences.Policy({"MIT", "Apache-2.0", "BSD-3-Clause", "ISC"}, {"copyleft": {"MPL-2.0"}})
MPL = "Mozilla Public License Version 2.0\n\nthe terms"


def package(folder: Path, name: str, licence: str | None, files: dict[str, str] | None = None, **more) -> dict:
    """A crate of made-up `cargo metadata`, with its sources in `folder`."""
    (folder / name).mkdir(parents=True)
    for file, text in (files or {}).items():
        (folder / name / file).parent.mkdir(parents=True, exist_ok=True)
        (folder / name / file).write_text(text, encoding="utf-8")
    return {"id": name, "name": name, "version": "1.0.0", "license": licence, "source": "registry",
            "manifest_path": str(folder / name / "Cargo.toml"), **more}


@pytest.mark.parametrize(("expression", "chosen"), [
    ("Apache-2.0 OR MIT", ["MIT"]),
    ("Unlicense/MIT", ["MIT"]),
    ("ISC AND (Apache-2.0 OR ISC)", ["ISC", "Apache-2.0"]),
    ("(GPL-3.0 OR MIT) AND BSD-3-Clause", ["MIT", "BSD-3-Clause"]),
    ("GPL-3.0 AND MIT", None),
    ("Apache-2.0 WITH LLVM-exception", None),
])
def test_an_expression_is_satisfied_by_usable_licences_only(expression, chosen):
    assert licences.choose(expression, POLICY.allowed.__contains__) == chosen


def test_only_normal_dependencies_of_the_programs_are_listed():
    def node(key: str, **deps: str | None) -> dict:
        return {"id": key, "deps": [{"pkg": dep, "dep_kinds": [{"kind": kind}]} for dep, kind in deps.items()]}

    names = ["luzd", "ours", "linked", "below", "tested", "built"]
    metadata = {
        "packages": [{"id": n, "name": n, "source": None if n in ("luzd", "ours") else "registry"} for n in names],
        "resolve": {"root": None, "nodes": [
            node("luzd", ours=None, tested="dev", built="build"), node("ours", linked=None),
            node("linked", below=None), node("below"), node("tested"), node("built"),
        ]},
    }
    assert sorted(p["name"] for p in notices.shipped_crates(metadata, ("luzd",))) == ["below", "linked"]
    with pytest.raises(SystemExit, match="not every program"):
        notices.shipped_crates(metadata, ("luzd", "luzctl"))


def test_licence_files_and_copyright_come_from_the_crate(tmp_path: Path):
    files = {"LICENSE-MIT": "Copyright (c) 2020 Ada\r\nPermission is granted", "c/LICENSE": "Copyright 2019 Bob",
             "src/license.rs": "Copyright 2001 code"}
    [one] = notices.rust_components([package(tmp_path, "sample", "MIT", files)], POLICY)
    assert one.copyright == ["Copyright (c) 2020 Ada", "Copyright 2019 Bob"]
    assert len(one.texts) == 2
    assert one.source == "https://crates.io/crates/sample/1.0.0"


def test_a_crate_without_a_licence_file_gets_the_standard_text_with_its_authors(tmp_path: Path):
    crates = [package(tmp_path, "bare", "MIT OR Apache-2.0", authors=["Ada"]),
              package(tmp_path, "notice-only", "BSD-3-Clause", {"NOTICE": "thanks"}),
              package(tmp_path, "cssish", "MPL-2.0", {"LICENSE": MPL}), package(tmp_path, "copyleft", "MPL-2.0")]
    policy = licences.Policy(POLICY.allowed, {"copyleft": {"MPL-2.0"}, "cssish": {"MPL-2.0"}})
    by_name = {one.name: one for one in notices.rust_components(crates, policy)}
    assert "Copyright (c) Ada" in by_name["bare"].texts[0]
    assert by_name["bare"].copyright == ["Authors: Ada"]
    assert by_name["notice-only"].texts[0] == "thanks"
    assert "the authors of notice-only" in by_name["notice-only"].texts[1]
    assert by_name["copyleft"].texts == [MPL]


@pytest.mark.parametrize(("licence", "message"), [
    ("GPL-3.0", "broken 1.0.0: licence `GPL-3.0` is not allowed"),
    ("MPL-2.0", "not allowed"),
    (None, "broken 1.0.0: no usable licence"),
    ("ISC", "no standard text of `ISC`"),
])
def test_a_component_without_a_usable_licence_stops_the_build(tmp_path: Path, licence, message):
    with pytest.raises(SystemExit, match=message):
        notices.rust_components([package(tmp_path, "broken", licence)], POLICY)


def test_the_policy_is_read_from_deny_toml():
    policy = licences.Policy.read()
    assert "MIT" in policy.allowed and "GPL-3.0" not in policy.allowed
    assert "MPL-2.0" in policy.for_crate("selectors") and "MPL-2.0" not in policy.for_crate("serde")


def test_npm_packages_of_the_bundle_are_listed(tmp_path: Path):
    lock = {"": {}, "node_modules/react": {"resolved": "https://registry/react.tgz"},
            "node_modules/vite": {"dev": True}, "node_modules/typescript": {"dev": True},
            "node_modules/@types/react": {}, "node_modules/other-os": {"optional": True}}
    (tmp_path / "package-lock.json").write_text(json.dumps({"packages": lock}), encoding="utf-8")
    for name, licence in (("react", "MIT"), ("vite", "MIT")):
        folder = tmp_path / "node_modules" / name
        folder.mkdir(parents=True)
        manifest = {"version": "2.0.0", "license": licence, "author": {"name": "Ada"}}
        (folder / "package.json").write_text(json.dumps(manifest), encoding="utf-8")
        bundled = "\n# Licenses of bundled dependencies\n> Copyright 2001 Inside" if name == "vite" else ""
        (folder / "LICENSE.md").write_text(f"Copyright (c) 2024 {name}{bundled}", encoding="utf-8")
    found = notices.npm_components(tmp_path, POLICY)
    assert [one.name for one in found] == ["react", "vite"]
    assert found[0].source == "https://registry/react.tgz"
    assert found[1].texts == ["Copyright (c) 2024 vite"] and found[1].copyright == ["Copyright (c) 2024 vite"]
    (tmp_path / "node_modules" / "react" / "package.json").unlink()
    with pytest.raises(SystemExit, match="run `npm ci`"):
        notices.npm_components(tmp_path, POLICY)


def test_identical_texts_are_written_once_and_the_mpl_source_is_named():
    def one(name: str, licence: str, text: str) -> licences.Component:
        return licences.Component(name, "1.0.0", licence, ["Copyright 2020 Ada"], [text], f"https://src/{name}")

    page = notices.render([one("b", "MIT", "same  text"), one("a", "MIT", "same text"), one("m", "MPL-2.0", MPL)])
    assert "COMPONENTS (3)" in page and "LICENCE TEXTS (2)" in page
    assert "Text 1. Used by: a 1.0.0, b 1.0.0" in page
    assert "  m 1.0.0: https://src/m" in page


def test_webview2_brings_microsofts_loader_with_it():
    crate = licences.Component("webview2-com-sys", "0.39.1", "MIT", [], [], "")
    names = [one.name for one in notices.other_components([crate], "1.0.0")]
    assert names[0] == "Rust standard library" and names[-1] == "Microsoft Edge WebView2 Loader"
    assert len(notices.other_components([], "1.0.0")) == len(names) - 1


def test_data_and_the_installer_are_named_too():
    page = notices.render(notices.other_components([], "1.0.0"))
    for holder in ("Peter Bakondy", "The Android Open Source Project", "NSIS source code", "Tauri Programme"):
        assert holder in page
