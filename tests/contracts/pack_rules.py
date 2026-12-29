# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Rules of pack manifests that JSON Schema cannot express (docs/packs.md, "Rules outside the schema")."""

from collections import Counter


def pack_rule_errors(pack: dict) -> list[str]:
    errors = []
    paths = Counter(f["path"] for f in pack["files"])
    if repeated := sorted(p for p, n in paths.items() if n > 1):
        errors.append(f"file paths are not unique: {repeated}")
    lvb = pack["lvb"]
    if lvb["minor_min"] > lvb["minor_max"]:
        errors.append("lvb.minor_min is above lvb.minor_max")
    return errors


def compatible(image: dict, runtime: dict) -> bool:
    """Whether `runtime` can boot `image`: same guest arch on the host, overlapping lvb range."""
    a, b = image["lvb"], runtime["lvb"]
    same_arch = image["platform"]["arch"] == runtime["platform"]["arch"]
    overlap = a["major"] == b["major"] and a["minor_min"] <= b["minor_max"] and b["minor_min"] <= a["minor_max"]
    return same_arch and overlap
