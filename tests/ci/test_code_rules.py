# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Tests of ci/check_code_rules.py on synthetic packages and names."""

from pathlib import Path

import check_code_rules as rules_check

VMM = rules_check.VMM
RULES = {
    "groups": {
        "platform": {"rank": 0, "internal": True, "unsafe": True},
        "hypervisor": {"rank": 2, "internal": True, "unsafe": True},
        "devices": {"rank": 4, "internal": False, "unsafe": False},
        "board": {"rank": 5, "internal": True, "unsafe": False},
        "bins": {"rank": 7, "internal": False, "unsafe": False},
    },
    "backends": {"crates": ["luz-hypervisor-whp"], "dependents": ["luzvm"]},
    "names": {"banned": ["fix", "fast", "new", "temp"]},
}


def package(name: str, group: str, deps: list[str]) -> dict:
    manifest = VMM / "bins" / name / "Cargo.toml" if group == "bins" else VMM / "crates" / group / name / "Cargo.toml"
    return {
        "name": name,
        "manifest_path": str(manifest),
        "dependencies": [{"name": d, "kind": None} for d in deps],
        "targets": [],
    }


def test_words_split_snake_kebab_and_camel():
    assert rules_check.words("luz-dev-blk") == ["luz", "dev", "blk"]
    assert rules_check.words("FastPathCPU_queue") == ["fast", "path", "cpu", "queue"]


def test_banned_word_is_whole_word_only():
    banned = {"temp", "new"}
    assert rules_check.banned_in("temperature_model", banned) == set()
    assert rules_check.banned_in("temp_buffer", banned) == {"temp"}
    assert rules_check.banned_in("NewQueue", banned) == {"new"}


def test_dependency_down_the_layers_passes():
    packages = [
        package("luz-platform", "platform", []),
        package("luz-dev-blk", "devices", ["luz-platform"]),
        package("luz-board", "board", ["luz-dev-blk"]),
    ]
    assert rules_check.check_dependencies(packages, RULES) == []


def test_dependency_up_the_layers_fails():
    packages = [package("luz-platform", "platform", ["luz-board"]), package("luz-board", "board", [])]
    errors = rules_check.check_dependencies(packages, RULES)
    assert len(errors) == 1 and "not down the layers" in errors[0]


def test_device_crates_do_not_depend_on_each_other():
    packages = [package("luz-dev-blk", "devices", ["luz-dev-net"]), package("luz-dev-net", "devices", [])]
    assert len(rules_check.check_dependencies(packages, RULES)) == 1


def test_only_allowed_crates_use_a_hypervisor_backend():
    packages = [
        package("luz-hypervisor-whp", "hypervisor", []),
        package("luz-board", "board", ["luz-hypervisor-whp"]),
        package("luzvm", "bins", ["luz-hypervisor-whp"]),
    ]
    errors = rules_check.check_dependencies(packages, RULES)
    assert errors == ["luz-board: depends on the hypervisor backend luz-hypervisor-whp"]


def test_item_names_skip_comments_strings_and_constructor(tmp_path: Path):
    source = tmp_path / "queue.rs"
    source.write_text(
        '// fn fix_comment() {}\nconst fn fast_len() {}\nfn new() {}\nlet s = "fn temp_str";\n',
        encoding="utf-8",
    )
    code = rules_check.strip_comments_and_strings(source.read_text(encoding="utf-8"))
    names = [m.group(1) for m in rules_check.ITEM_NAME.finditer(code)]
    assert names == ["fast_len", "new"]
