# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Licences of third-party components for `third_party_notices.py`: the policy of `deny.toml`, SPDX expressions, the
licence files of a package and the standard texts for a package that ships none."""

from __future__ import annotations

import re
import tomllib
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
TEXTS = Path(__file__).resolve().parent / "licence_texts"
# Licences of the Manager's npm packages beyond `deny.toml`, which covers Cargo only: the fonts and tslib.
NPM_EXTRA = {"OFL-1.1", "0BSD"}
# The order in which a side of an `OR` is taken.
PREFERENCE = ("MIT", "Apache-2.0", "BSD-3-Clause")
LICENCE_NAME = re.compile(r"(?i)^(licen[sc]es?|copying|copyright|notice|unlicense)([-_.].*)?$")
CODE_SUFFIXES = {".rs", ".py", ".c", ".h", ".js", ".mjs", ".ts", ".json", ".toml", ".yml", ".yaml"}
# A line that names a holder, not the placeholder or the prose of a licence text.
COPYRIGHT = re.compile(r"^\W*(?:portions\s+)?copyright\s+(?:\(c\)|©|\d{4})", re.IGNORECASE)


@dataclass
class Component:
    name: str
    version: str
    licence: str
    copyright: list[str]
    texts: list[str]
    source: str


@dataclass
class Policy:
    """The `allow` list of `deny.toml` and its exceptions by crate."""

    allowed: set[str]
    exceptions: dict[str, set[str]]

    @classmethod
    def read(cls, path: Path = REPO / "deny.toml") -> Policy:
        licences = tomllib.loads(path.read_text(encoding="utf-8"))["licenses"]
        exceptions = {entry["crate"]: set(entry["allow"]) for entry in licences.get("exceptions", [])}
        return cls(set(licences["allow"]), exceptions)

    def for_crate(self, name: str) -> set[str]:
        return self.allowed | self.exceptions.get(name, set())


def choose(expression: str, usable: Callable[[str], bool]) -> list[str] | None:
    """The licences that satisfy `expression` using only `usable` ones; None when there is no such choice."""
    tokens = re.findall(r"\(|\)|[^\s()]+", expression.replace("/", " OR "))

    def either() -> list[str] | None:
        options = [both()]
        while tokens and tokens[0] == "OR":
            tokens.pop(0)
            options.append(both())
        found = [option for option in options if option is not None]
        return min(found, key=rank) if found else None

    def both() -> list[str] | None:
        parts = [atom()]
        while tokens and tokens[0] == "AND":
            tokens.pop(0)
            parts.append(atom())
        if any(part is None for part in parts):
            return None
        return list(dict.fromkeys(licence for part in parts for licence in part))

    def atom() -> list[str] | None:
        token = tokens.pop(0)
        if token == "(":
            inner = either()
            tokens.pop(0)
            return inner
        if tokens and tokens[0] == "WITH":
            tokens.pop(0)
            token = f"{token} WITH {tokens.pop(0)}"
        return [token] if usable(token) else None

    return either() if tokens else None


def rank(licences: list[str]) -> list[int]:
    return [PREFERENCE.index(name) if name in PREFERENCE else len(PREFERENCE) for name in licences]


def read_text(path: Path) -> str:
    text = path.read_text(encoding="utf-8-sig", errors="replace").replace("\r\n", "\n")
    return "\n".join(line.rstrip() for line in text.split("\n")).strip("\n")


def licence_files(folder: Path, named: str | None = None) -> tuple[list[Path], bool]:
    """Every licence file in the package, and whether one of them is the package's own (at its top)."""
    found = [
        path for path in folder.rglob("*")
        if LICENCE_NAME.match(path.name) and path.suffix.lower() not in CODE_SUFFIXES and path.is_file()
        and "node_modules" not in path.relative_to(folder).parts
    ]
    if named and (folder / named).is_file():
        found.append(folder / named)
    # A NOTICE alone grants nothing.
    own = any(path.parent == folder and not path.name.lower().startswith("notice") for path in found)
    if named and (folder / named).is_file():
        own = True
    return sorted(set(found), key=lambda path: path.relative_to(folder).as_posix()), own


def standard_text(licence: str, holders: str, donors: dict[str, str]) -> str | None:
    """The standard text of an SPDX licence, naming `holders` where the text has a place for them."""
    for folder in (TEXTS, REPO / "LICENSES"):
        path = folder / f"{licence}.txt"
        if path.is_file():
            return read_text(path).replace("<year> <copyright holders>", holders)
    return donors.get(licence)


def copyright_lines(texts: list[str]) -> list[str]:
    lines = (line.strip(" *#/") for text in texts for line in text.split("\n") if COPYRIGHT.match(line))
    return list(dict.fromkeys(lines))[:12]


def component(
    name: str, version: str, expression: str | None, folder: Path, source: str,
    allowed: set[str], authors: str = "", named: str | None = None, donors: dict[str, str] | None = None,
) -> Component:
    """One third-party package with its texts; ends the run when it has no usable licence."""
    label = f"{name} {version}"
    if expression and choose(expression, allowed.__contains__) is None:
        raise SystemExit(f"{label}: licence `{expression}` is not allowed by the policy (deny.toml)")
    paths, own = licence_files(folder, named)
    texts = [read_text(path) for path in paths]
    holders = copyright_lines(texts)
    if not own:
        if not expression:
            raise SystemExit(f"{label}: no usable licence (no SPDX expression and no licence file)")
        known = donors or {}
        chosen = choose(expression, lambda one: one in allowed and standard_text(one, "", known) is not None)
        if chosen is None:
            raise SystemExit(f"{label}: no usable licence (no licence file, no standard text of `{expression}`)")
        named_holders = authors or f"the authors of {name}"
        texts += [standard_text(one, named_holders, known) for one in chosen]
    if not holders:
        holders = [f"Authors: {authors}" if authors else "No copyright line in the package"]
    return Component(name, version, expression or "see the licence text", holders, texts, source)
