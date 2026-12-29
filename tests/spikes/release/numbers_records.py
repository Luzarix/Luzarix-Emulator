# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The results of `release_numbers.py` on the disk: one file for each measurement, written the moment it ends, so that a
run which was cut off goes on with what is missing; and the median and range over the rounds."""

from __future__ import annotations

import json
import os
import statistics
import time
from pathlib import Path

DONE = "done"               # counts
DISTURBED = "disturbed"     # other programs took the processor meanwhile: measured again, never averaged
FAILED = "failed"
SKIPPED = "skipped"         # not begun: the computer was busy or had no room


def write_json(path: Path, value) -> None:
    """The whole file or the one before it, also when the power goes away meanwhile."""
    part = path.with_name(path.name + ".part")
    with open(part, "w", encoding="utf-8", newline="\n") as file:
        json.dump(value, file, indent=1, ensure_ascii=False)
        file.flush()
        os.fsync(file.fileno())
    for attempt in range(20):       # a virus scanner or a reader may hold the old file for a moment
        try:
            os.replace(part, path)
            return
        except PermissionError:
            if attempt == 19:
                raise
            time.sleep(0.1)


def read_json(path: Path) -> dict | None:
    """What the file holds; `None` when it is not there or damaged."""
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return value if isinstance(value, dict) else None


def figures(values: list[float]) -> dict:
    return {"median": round(statistics.median(values), 3), "lowest": min(values), "highest": max(values), "runs": len(values)}


def numbers_in(value, path: str = "") -> dict[str, float]:
    """Every number in nested dictionaries by its path; lists are details of one run and stay there."""
    if isinstance(value, dict):
        found: dict[str, float] = {}
        for name, inner in value.items():
            found |= numbers_in(inner, f"{path}.{name}" if path else str(name))
        return found
    return {path: value} if isinstance(value, (int, float)) and not isinstance(value, bool) else {}


def part_of(key: str) -> str:
    return key.rsplit("-", 1)[0]


class Records:
    """The measurements of one run in `folder`. `about` says what was measured and how: a record of other programs, another
    image or a trial counts as missing."""

    def __init__(self, folder: Path, about: dict):
        self.folder, self.about = folder, about
        (folder / "earlier").mkdir(parents=True, exist_ok=True)

    def path(self, key: str) -> Path:
        return self.folder / f"{key}.json"

    def get(self, key: str) -> dict | None:
        record = read_json(self.path(key))
        return record if record and record.get("about") == self.about else None

    def state(self, key: str) -> str | None:
        return (self.get(key) or {}).get("state")

    def missing(self, keys: list[str]) -> list[str]:
        return [key for key in keys if self.state(key) != DONE]

    def put(self, key: str, record: dict) -> None:
        """Keeps the record; the one it replaces moves to `earlier`."""
        path = self.path(key)
        if path.exists():
            number = 1
            while (kept := self.folder / "earlier" / f"{key}.{number}.json").exists():
                number += 1
            os.replace(path, kept)
        write_json(path, {"about": self.about, **record})

    def earlier(self, key: str) -> list[dict]:
        """The records which the kept one replaced, the oldest first."""
        paths = sorted((self.folder / "earlier").glob(f"{key}.*.json"), key=lambda path: int(path.stem.rsplit(".", 1)[1]))
        return [record for path in paths if (record := read_json(path)) and record.get("about") == self.about]

    def attempts(self, key: str) -> list[dict]:
        """How the attempts before the kept one ended: a number that needed several says so."""
        return [{name: record[name] for name in ("started", "state", "why", "error") if name in record}
                for record in self.earlier(key)]

    def android_boots(self) -> list[dict]:
        """Every boot of Android in this run, also those of measurements that failed or do not count."""
        records = [record for key, kept in self.all().items() for record in (*self.earlier(key), kept)]
        return [boot for record in records for boot in (record.get("found") or {}).get("android_boots") or []]

    def all(self) -> dict[str, dict]:
        found = {path.stem: self.get(path.stem) for path in sorted(self.folder.glob("*.json"))}
        return {key: record for key, record in found.items() if record}

    def summary(self) -> dict:
        """Median, lowest and highest of every number of a part, over its rounds that count."""
        values: dict[str, dict[str, list[float]]] = {}
        for key, record in self.all().items():
            if record.get("state") != DONE:
                continue
            for path, value in numbers_in(record.get("found") or {}).items():
                values.setdefault(part_of(key), {}).setdefault(path, []).append(value)
        return {part: {path: figures(seen) for path, seen in paths.items()} for part, paths in values.items()}
