# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Contract lvb/1: the examples validate, and broken boards are rejected (WU-A0-04)."""

import copy

import pytest

from lvb_rules import board_rule_errors
from schema_tools import DOCS, load_json, schema_errors

SCHEMA = "lvb.schema.json"
EXAMPLES = sorted((DOCS / "examples").glob("lvb-*.json"))


def x86_board() -> dict:
    return copy.deepcopy(load_json(DOCS / "examples" / "lvb-x86_64-minimal.json"))


def without(items: list[dict], **match) -> list[dict]:
    return [i for i in items if any(i.get(k) != v for k, v in match.items())]


def test_examples_exist_for_both_architectures():
    archs = {load_json(path)["arch"] for path in EXAMPLES}
    assert archs == {"x86_64", "arm64"}


@pytest.mark.parametrize("path", EXAMPLES, ids=lambda p: p.name)
def test_example_validates(path):
    board = load_json(path)
    assert schema_errors(SCHEMA, board) == []
    assert board_rule_errors(board) == []


def broken_boards() -> dict:
    cases = {}
    board = x86_board()
    board["devices"] = without(board["devices"], type="virtio-input", kind="keyboard")
    cases["missing keyboard"] = board
    board = x86_board()
    board["arch"] = "arm64"
    cases["x86 interrupts on arm64"] = board
    board = x86_board()
    board["devices"].append({"type": "virtio-snd", "id": "snd0"})
    cases["sound in minimal"] = board
    board = x86_board()
    next(d for d in board["disks"] if d["role"] == "super")["readonly"] = False
    cases["writable super"] = board
    board = x86_board()
    board["devices"][0]["queue_size"] = 256
    cases["unknown device field"] = board
    board = x86_board()
    board["devices"].append({"type": "virtio-gpu", "id": "gpu1", "mode": "2d", "displays": board["devices"][6]["displays"]})
    cases["two gpus"] = board
    board = x86_board()
    board["lvb"] = "2.0"
    cases["other major version"] = board
    board = x86_board()
    board["cpu"]["required_features"] = ["avx2"]
    cases["x86 without xsave"] = board
    return cases


@pytest.mark.parametrize("case", sorted(broken_boards()))
def test_broken_board_is_rejected_by_schema(case):
    assert schema_errors(SCHEMA, broken_boards()[case]) != []


def test_gpt_partitions_must_share_device_settings():
    board = x86_board()
    board["disks"][0]["queues"] = 1
    assert any("GPT disk os" in e for e in board_rule_errors(board))


def test_pci_slots_are_unique():
    board = x86_board()
    board["devices"][0]["pci_slot"] = 2
    assert any("PCI slots" in e for e in board_rule_errors(board))


def test_rules_outside_schema_catch_duplicates():
    board = x86_board()
    board["channels"]["console"][1]["index"] = 0
    board["channels"]["vsock"].append({"port": 5555, "name": "adbd-second"})
    board["devices"][1]["id"] = "console0"
    errors = board_rule_errors(board)
    assert any("console indexes" in e for e in errors)
    assert any("vsock ports" in e for e in errors)
    assert any("device ids" in e for e in errors)
