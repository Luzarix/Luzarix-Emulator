# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The resource numbers of an app that an overlay names (`<overlay>/target.txt`).

An overlay that replaces a whole XML file of an app uses the app's own attributes, and those are numbers which every build
of the app gives out anew. `target.txt` keeps the ones in use and the hash of the resource table they come from. The
overlay is linked against a stand-in made of it; the image is refused when its app has another table (`luzrom/rro.py`).

After a new base image: python target_names.py <overlay folder> <the app's APK of that image>
"""

from __future__ import annotations

import hashlib
import re
import subprocess
import sys
import zipfile
from dataclasses import dataclass
from pathlib import Path

NAMES = "target.txt"
HEAD = """# The numbers of the target's resources this overlay names; written by ../target_names.py, not by hand.
# package {package}
# file {file}
# resources.arsc {table}
"""
FLAG = re.compile(r"(\w+)\((0x\w+)\)=(0x\w+)")


@dataclass(frozen=True)
class Target:
    package: str
    file: str               # in the image, with the partition: system_ext/priv-app/…
    table: str              # SHA-256 of its resources.arsc
    names: dict[str, tuple[str, str]]       # attr/numRows → its number and what aapt2 says of its kind


def read(folder: Path) -> Target | None:
    path = folder / NAMES
    if not path.is_file():
        return None
    said, names = {}, {}
    for line in path.read_text(encoding="utf-8").splitlines():
        words = line.lstrip("# ").split(maxsplit=2)
        if not line.startswith("#"):
            names[words[1]] = (words[0], words[2] if len(words) > 2 else "")
        elif len(words) == 2:
            said[words[0]] = words[1]
    return Target(said["package"], said["file"], said["resources.arsc"], names)


def table_of(apk: Path) -> str:
    with zipfile.ZipFile(apk) as archive:
        return hashlib.sha256(archive.read("resources.arsc")).hexdigest()


def used(folder: Path, package: str) -> set[str]:
    """What the overlay's files name of the target: its attributes and `@*package:type/name`."""
    text = "".join(path.read_text(encoding="utf-8") for path in sorted(folder.glob("res/xml*/*.xml")))
    prefix = re.search(rf'xmlns:(\w+)="http://schemas\.android\.com/apk/prv/res/{re.escape(package)}"', text)
    attributes = re.findall(rf"\b{prefix[1]}:(\w+)=", text) if prefix else []
    return {f"attr/{name}" for name in attributes} | set(re.findall(rf"@\*{re.escape(package)}:(\w+/\w+)", text))


def resource(name: str, kind: str) -> str:
    """One entry of the stand-in; its value never matters, only its name and, for an attribute, what it takes."""
    group, word = name.split("/")
    if group == "attr":
        flags = "".join(f'<flag name="{flag}" value="{value}" />' for flag, _, value in FLAG.findall(kind))
        formats = "" if flags else f' format="{kind}"'
        return f'<attr name="{word}"{formats}>{flags}</attr>'
    if group == "style":
        return f'<style name="{word}" />'
    return f'<item type="{group}" name="{word}">{"0dp" if group == "dimen" else "@null"}</item>'


def stand_in(target: Target, work: Path, aapt2: Path, android_jar: Path, run) -> Path:
    """An APK with the target's package name and the numbers of `target.txt`, to link an overlay against."""
    (work / "res" / "values").mkdir(parents=True)
    entries = "\n".join(resource(name, kind) for name, (_, kind) in sorted(target.names.items()))
    (work / "res" / "values" / "names.xml").write_text(f"<resources>\n{entries}\n</resources>\n", encoding="utf-8")
    (work / "ids.txt").write_text("".join(f"{target.package}:{name} = {number}\n" for name, (number, _)
                                          in sorted(target.names.items())), encoding="utf-8")
    (work / "AndroidManifest.xml").write_text(
        f'<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{target.package}" />', encoding="utf-8")
    run(aapt2, "compile", "--dir", work / "res", "-o", work / "names.flata")
    run(aapt2, "link", "-o", work / "target.apk", "-I", android_jar, "--manifest", work / "AndroidManifest.xml",
        "--stable-ids", work / "ids.txt", work / "names.flata")
    return work / "target.apk"


def renew(folder: Path, apk: Path, aapt2: Path) -> str:
    """The text of `target.txt` for the app `apk`."""
    old = read(folder)
    dump = subprocess.run([str(aapt2), "dump", "resources", str(apk)], capture_output=True, text=True, encoding="utf-8",
                          errors="replace", check=True).stdout
    wanted, found = used(folder, old.package), {}
    for number, name, kind in re.findall(r"^ +resource (0x\w+) (\S+)\n((?:(?! +resource | +type ).*\n)*)", dump, re.M):
        if name in wanted:
            declared = re.search(r"\(attr\) type=(\S+)", kind)
            flags = " ".join(f"{flag}({own})={value}" for flag, own, value in FLAG.findall(kind))
            found[name] = (number, (flags or declared[1]) if declared else "")
    if wanted - found.keys():
        raise SystemExit(f"{apk.name} has no {', '.join(sorted(wanted - found.keys()))}")
    lines = "".join(f"{number} {name} {kind}".rstrip() + "\n" for name, (number, kind) in sorted(found.items()))
    return HEAD.format(package=old.package, file=old.file, table=table_of(apk)) + lines


if __name__ == "__main__":
    from build_overlays import AAPT2

    text = renew(Path(sys.argv[1]), Path(sys.argv[2]), AAPT2)
    (Path(sys.argv[1]) / NAMES).write_bytes(text.encode())
    print(text)
