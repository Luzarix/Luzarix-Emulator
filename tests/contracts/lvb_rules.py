# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Rules of lvb/1 that JSON Schema cannot express (docs/board.md, "Rules outside the schema").

`luz-board` implements the same rules in Rust at stage A4; this module checks the examples until then.
"""

from collections import Counter

ALLOWED_REFRESH_HZ = {30, 60, 90, 120}


def duplicates(values) -> list:
    return sorted(v for v, n in Counter(values).items() if n > 1)


def devices_of(board: dict, device_type: str) -> list[dict]:
    return [d for d in board["devices"] if d["type"] == device_type]


def console_errors(board: dict) -> list[str]:
    indexes = [c["index"] for c in board["channels"]["console"]]
    errors = []
    if sorted(indexes) != list(range(len(indexes))):
        errors.append(f"console indexes are not unique and contiguous from 0: {sorted(indexes)}")
    consoles = devices_of(board, "virtio-console")
    if consoles and consoles[0]["ports"] != len(indexes):
        errors.append(f"virtio-console ports {consoles[0]['ports']} != {len(indexes)} console channels")
    return errors


def gpt_errors(board: dict) -> list[str]:
    """lvb 1.1: partitions of one GPT disk share the device settings; fixed PCI slots are unique."""
    errors = []
    by_disk: dict[str, set] = {}
    for disk in board["disks"]:
        if "gpt_disk" in disk:
            by_disk.setdefault(disk["gpt_disk"], set()).add((disk["device"], disk.get("queues", 1)))
    for name, settings in by_disk.items():
        if len(settings) > 1:
            errors.append(f"GPT disk {name}: partitions disagree on device settings {sorted(settings)}")
    if repeated := duplicates([d["pci_slot"] for d in board["devices"] if "pci_slot" in d]):
        errors.append(f"PCI slots are not unique: {repeated}")
    return errors


def board_rule_errors(board: dict) -> list[str]:
    channels = board["channels"]
    errors = console_errors(board) + gpt_errors(board)
    checks = {
        "device ids": [d["id"] for d in board["devices"]],
        "vsock ports": [c["port"] for c in channels["vsock"]],
        "channel names": [c["name"] for c in channels["console"] + channels["vsock"]],
        "disk roles": [d["role"] for d in board["disks"]],
        "input kinds": [d["kind"] for d in devices_of(board, "virtio-input")],
        "net roles": [d["role"] for d in devices_of(board, "virtio-net")],
    }
    for what, values in checks.items():
        if repeated := duplicates(values):
            errors.append(f"{what} are not unique: {repeated}")
    return errors
