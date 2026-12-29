# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The apps the board leaves out (rom/overlay/cleanup.json, rom/pipeline/luzrom/cleanup.py)."""

import json
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import cleanup, erofs  # noqa: E402


def test_the_list_names_a_reason_for_every_app():
    data = json.loads(cleanup.LIST.read_text(encoding="utf-8"))
    for section in ("remove", "later", "keep"):
        assert data[section], section
        assert all(entry["reason"] and (entry.get("package") or "/etc/" in "/" + entry["path"]) for entry in data[section])
    assert {entry["partition"] for entry in data["remove"]} <= set(cleanup.PARTITIONS)
    packages = [entry["package"] for entry in data["remove"] if "package" in entry]
    assert "org.chromium.webview_shell" in packages and len(packages) == len(set(packages))


def test_listed_folders_go_and_the_check_accepts_them(tmp_path):
    listing = tmp_path / "cleanup.json"
    listing.write_text(json.dumps({"remove": [
        {"partition": "product", "path": "app/Browser2", "package": "x", "reason": "test"},
        {"partition": "system_ext", "path": "etc/init/a.rc", "reason": "test"}]}), encoding="utf-8")
    tree = tmp_path / "tree"
    (tree / "app" / "Browser2" / "oat").mkdir(parents=True)
    (tree / "app" / "Browser2" / "Browser2.apk").write_bytes(b"apk")
    (tree / "app" / "Other").mkdir()
    removed = cleanup.remove(tree, "product_a", listing)
    assert set(removed) == {"/app/Browser2", "/app/Browser2/oat", "/app/Browser2/Browser2.apk"}
    assert all(isinstance(path, cleanup.Removed) for path in removed)
    assert not (tree / "app" / "Browser2").exists() and (tree / "app" / "Other").is_dir()
    before = {"/": 1, "/app": 1, "/app/Other": 1, "/app/Browser2": 1, "/app/Browser2/oat": 1, "/app/Browser2/Browser2.apk": 1}
    after = {"/": 1, "/app": 1, "/app/Other": 1}
    assert erofs.compare(before, after, set(), set(removed)) == []
    assert erofs.compare(before, after, set()) != []
    assert cleanup.remove(tree, "system_a", listing) == []
    rule = tree / "etc" / "init" / "a.rc"
    rule.parent.mkdir(parents=True)
    rule.write_text("on boot", encoding="utf-8")
    assert cleanup.remove(tree, "system_ext_a", listing) == ["/etc/init/a.rc"] and not rule.exists()
    with pytest.raises(FileNotFoundError):
        cleanup.remove(tree, "product_a", listing)
