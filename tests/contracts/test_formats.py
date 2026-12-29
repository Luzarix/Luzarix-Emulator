# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Contracts of WU-A0-06: device configuration, pack manifests, snapshot manifests."""

import copy

import pytest

from pack_rules import compatible, pack_rule_errors
from schema_tools import DOCS, load_json, schema_errors

EXAMPLES = DOCS / "examples"


def example(name: str) -> dict:
    return copy.deepcopy(load_json(EXAMPLES / name))


@pytest.mark.parametrize("path", sorted(EXAMPLES.glob("config-*.json")), ids=lambda p: p.name)
def test_config_example_validates(path):
    assert schema_errors("config.schema.json", load_json(path)) == []


@pytest.mark.parametrize(
    "change",
    [
        {"profile": "turbo"},
        {"luz_config": "2.0"},
        {"boot_properties": {"ro.secure": "0"}},
        {"cpu": {"count": 12}},
        {"display": {"refresh_hz": 240}},
        {"unknown": True},
    ],
    ids=["profile", "version", "non-androidboot property", "cpu count", "refresh", "unknown member"],
)
def test_broken_config_is_rejected(change):
    config = example("config-testing-custom.json")
    config.update(change)
    assert schema_errors("config.schema.json", config) != []


@pytest.mark.parametrize("path", sorted(EXAMPLES.glob("pack-*.json")), ids=lambda p: p.name)
def test_pack_example_validates(path):
    pack = load_json(path)
    assert schema_errors("pack.schema.json", pack) == []
    assert pack_rule_errors(pack) == []


def broken_packs() -> dict:
    cases = {}
    pack = example("pack-image-android-17-x86_64-none.json")
    pack["files"] = [f for f in pack["files"] if f["role"] != "super"]
    cases["image without super"] = pack
    pack = example("pack-image-android-17-x86_64-none.json")
    pack["licenses"][1].pop("sources_url")
    cases["GPL without sources"] = pack
    pack = example("pack-image-android-17-x86_64-none.json")
    pack["files"][0]["url"] = "http://insecure.example/kernel"
    cases["plain http"] = pack
    pack = example("pack-image-android-17-x86_64-none.json")
    pack["files"][0]["path"] = "../outside"
    cases["path escapes the pack"] = pack
    pack = example("pack-runtime-windows-x86_64.json")
    pack["platform"].pop("os")
    cases["runtime without os"] = pack
    return cases


@pytest.mark.parametrize("case", sorted(broken_packs()))
def test_broken_pack_is_rejected(case):
    assert schema_errors("pack.schema.json", broken_packs()[case]) != []


def test_image_and_runtime_compatibility():
    image = example("pack-image-android-17-x86_64-none.json")
    runtime = example("pack-runtime-windows-x86_64.json")
    assert compatible(image, runtime)
    image["lvb"]["minor_min"] = image["lvb"]["minor_max"] = 3
    assert not compatible(image, runtime)
    image = example("pack-image-android-17-x86_64-none.json")
    image["platform"]["arch"] = "arm64"
    assert not compatible(image, runtime)


def test_snapshot_example_validates():
    assert schema_errors("snapshot.schema.json", load_json(EXAMPLES / "snapshot-manifest.json")) == []


@pytest.mark.parametrize(
    "change",
    [{"format_version": 2}, {"memory": {"guest_mib": 2048, "files": []}}, {"disk": {}}],
    ids=["other format", "memory of no machine", "no size of the disk"],
)
def test_broken_snapshot_is_rejected(change):
    manifest = example("snapshot-manifest.json")
    manifest.update(change)
    assert schema_errors("snapshot.schema.json", manifest) != []
