# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Decodes WindowManager's view dump (`cmd window dump-visible-window-views`): a zip with one entry per
visible window, each the `ViewHierarchyEncoder` stream its app process wrote (`ViewDebug.dumpv2`).

Stream: `window:left` / `window:top` properties, the root view's property map (`M`, then pairs of a
short key and a typed value, ended by key 0; a view group's map holds `meta:__child__count__` and each
child as a nested map under `meta:__child__<i>`), then the map `propertyIndex` naming the keys.
Values: `Z` bool, `B` byte, `S` short, `I` int, `J` long, `F` float, `D` double, `R` UTF-8 string
(short length), `M` nested map, all big-endian.

Usage: python view_dump.py ZIP [--texts]   (prints a summary per window)
"""

from __future__ import annotations

import io
import struct
import sys
import zipfile
from dataclasses import dataclass, field
from typing import Any, Dict, List, Optional, Tuple

FORMATS = {b"Z": ">?", b"B": ">b", b"S": ">h", b"I": ">i", b"J": ">q", b"F": ">f", b"D": ">d"}


class Reader:
    def __init__(self, data: bytes):
        self.data, self.pos = data, 0

    def done(self) -> bool:
        return self.pos >= len(self.data)

    def tag(self) -> bytes:
        tag = self.data[self.pos:self.pos + 1]
        self.pos += 1
        return tag

    def value(self, tag: bytes) -> Any:
        if tag == b"M":                                      # a nested object: a child view
            return self.property_map()
        if tag == b"R":
            (length,) = struct.unpack_from(">h", self.data, self.pos)
            self.pos += 2
            text = self.data[self.pos:self.pos + length].decode("utf-8", "replace")
            self.pos += length
            return text
        fmt = FORMATS.get(tag)
        if fmt is None:
            raise ValueError(f"unknown value type {tag!r} at {self.pos - 1}")
        (value,) = struct.unpack_from(fmt, self.data, self.pos)
        self.pos += struct.calcsize(fmt)
        return value

    def key(self) -> int:
        if self.tag() != b"S":
            raise ValueError(f"expected a short key at {self.pos - 1}")
        return self.value(b"S")

    def property_map(self) -> Dict[int, Any]:
        values: Dict[int, Any] = {}
        while True:
            key = self.key()
            if key == 0:
                return values
            values[key] = self.value(self.tag())


@dataclass
class View:
    props: Dict[str, Any]
    children: List["View"] = field(default_factory=list)

    @property
    def name(self) -> str:
        return str(self.props.get("meta:__name__", ""))


def decode(data: bytes) -> Tuple[Dict[str, Any], Optional[View]]:
    """(window properties, root view) of one window's stream."""
    reader = Reader(data)
    loose: Dict[int, Any] = {}
    maps: List[Dict[int, Any]] = []
    while not reader.done():
        tag = reader.tag()
        if tag == b"M":
            maps.append(reader.property_map())
        elif tag == b"S":                                    # a property outside a map (window:left / top)
            key = reader.value(b"S")
            loose[key] = reader.value(reader.tag())
        else:
            raise ValueError(f"unexpected {tag!r} at {reader.pos - 1}")
    if not maps:
        return {}, None
    index_map = maps.pop()                                   # propertyIndex: key -> name
    names: Dict[int, str] = {}
    # The index map holds `__name__` then pairs written as (short id, string name): read them back
    # from the raw map — property_map() stored them as key -> value already.
    for key, value in index_map.items():
        if isinstance(value, str):
            names[key] = value
    window = {names.get(k, str(k)): v for k, v in loose.items()}

    def build(raw: Dict[int, Any]) -> View:
        props, children = {}, []
        for key, value in raw.items():
            name = names.get(key, str(key))
            if isinstance(value, dict):
                children.append((name, value))
            else:
                props[name] = value
        view = View(props)
        children.sort(key=lambda item: int(item[0].rsplit("__", 1)[-1]) if item[0].rsplit("__", 1)[-1].isdigit() else 0)
        view.children = [build(child) for _, child in children]
        return view

    return window, (build(maps[0]) if maps else None)


def walk(view: View, depth: int = 0):
    yield depth, view
    for child in view.children:
        yield from walk(child, depth + 1)


def load(path: str) -> Dict[str, Tuple[Dict[str, Any], Optional[View]]]:
    result = {}
    with zipfile.ZipFile(path) as archive:
        for entry in archive.infolist():
            result[entry.filename] = decode(archive.read(entry))
    return result


if __name__ == "__main__":
    windows = load(sys.argv[1])
    show_texts = "--texts" in sys.argv
    for name, (window, root) in windows.items():
        views = list(walk(root)) if root else []
        texts = [v.props.get("text:text") for _, v in views if v.props.get("text:text")]
        print(f"{name}: window {window}, {len(views)} views, {len(texts)} with text")
        if show_texts:
            print("   ", texts[:40])
    if "--props" in sys.argv:
        keys = sorted({k for _, (_, root) in windows.items() if root for _, v in walk(root) for k in v.props})
        print(len(keys), "property names:", keys)
