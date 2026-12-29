# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What went wrong inside Android during each boot of `release_numbers.py`: apps that did not answer, crashes, native programs that
were aborted. Read on the host after the device is off, from its Android log and from the service's `health`: ADB is not needed."""

from __future__ import annotations

import re
from collections import Counter
from pathlib import Path

LOG, LOG_BEFORE = "logcat.log", "logcat.1.log"          # docs/diagnostics.md, "The bound"
SEEN_IN_LOG = {
    "anr": re.compile(r"am_anr\s*: \[\d+,-?\d+,([^,\]]+)"),
    "crash": re.compile(r"am_crash\s*: \[-?\d+,\d+,([^,\]]+)"),
    "native_crash": re.compile(r"Fatal signal \d+ .* pid \d+ \(([^)]*)\)"),
}


class LogPlace:
    """Where the log of a device stood: a boot adds to the log of the one before it."""

    def __init__(self, folder: Path):
        self.folder = folder
        self.size, self.before = self.look()

    @staticmethod
    def whole(folder: Path) -> str:
        parts = [folder / name for name in (LOG_BEFORE, LOG)]
        return b"".join(part.read_bytes() for part in parts if part.is_file()).decode("utf-8", "replace")

    def look(self) -> tuple[int, int]:
        log, before = self.folder / LOG, self.folder / LOG_BEFORE
        return log.stat().st_size if log.is_file() else 0, before.stat().st_mtime_ns if before.is_file() else 0

    def text(self) -> str:
        """What was added since. A full log became the part before it meanwhile."""
        log, before = self.folder / LOG, self.folder / LOG_BEFORE
        now = log.read_bytes() if log.is_file() else b""
        turned = self.look()[1] != self.before
        return ((before.read_bytes()[self.size:] + now) if turned else now[self.size:]).decode("utf-8", "replace")


def in_log(text: str) -> dict[str, dict[str, int]]:
    return {kind: dict(Counter(pattern.findall(text))) for kind, pattern in SEEN_IN_LOG.items()}


def troubles(text: str, health: list[dict]) -> dict[str, dict[str, int]]:
    """How often, by kind and process. The log and the service's watcher see the same trouble, and either can miss one."""
    found = in_log(text)
    for issue in health:
        of_kind = found.setdefault(issue["kind"], {})
        of_kind[issue["process"]] = max(of_kind.get(issue["process"], 0), issue["count"])
    return {kind: processes for kind, processes in found.items() if processes}


def together(first: dict, second: dict) -> dict[str, dict[str, int]]:
    """The two halves of one boot, before and after it was saved."""
    return {kind: dict(Counter(first.get(kind, {})) + Counter(second.get(kind, {}))) for kind in {**first, **second}}


def over_boots(boots: list[dict]) -> dict:
    """In how many of the boots each trouble was seen, and how often: `boots` as `Bench.android` lists them."""
    seen, times = Counter(), Counter()
    for boot in boots:
        for kind, processes in boot["troubles"].items():
            for process, count in processes.items():
                seen[f"{kind} {process}"] += 1
                times[f"{kind} {process}"] += count
    return {"boots": len(boots), "with_trouble": sum(bool(boot["troubles"]) for boot in boots),
            "seen": {name: {"boots": number, "times": times[name]} for name, number in seen.most_common()}}
