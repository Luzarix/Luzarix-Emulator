# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The headers and AIDL files of Android's sources that `build_video.sh` compiles against (`sources.json`).

    python3 sources.py fetch <downloads>               downloads what is missing
    python3 sources.py unpack <downloads> <target>     checks everything and unpacks it into a new folder
"""

from __future__ import annotations

import gzip
import hashlib
import io
import json
import shutil
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

PINS = json.loads((Path(__file__).resolve().parent / "sources.json").read_text(encoding="utf-8"))


def checked(data: bytes, wanted: str, name: str) -> bytes:
    actual = hashlib.sha256(data).hexdigest()
    if actual != wanted:
        raise SystemExit(f"{name}: sha256 {actual}, expected {wanted}")
    return data


def fetch(downloads: Path) -> None:
    downloads.mkdir(parents=True, exist_ok=True)
    for entry in [*PINS["archives"], PINS["build_tools"]]:
        target = downloads / entry["file"]
        if not target.is_file():
            print(f"downloading {entry['file']}")
            partial = target.with_suffix(".part")
            with urllib.request.urlopen(entry["url"], timeout=120) as source, partial.open("wb") as out:
                shutil.copyfileobj(source, out)
            partial.replace(target)


def unpack(downloads: Path, target: Path) -> None:
    target.mkdir(parents=True)
    for entry in PINS["archives"]:
        data = checked(gzip.decompress((downloads / entry["file"]).read_bytes()), entry["tar_sha256"], entry["file"])
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            # Without test streams, and without links into the rest of Android.
            files = [member for member in archive.getmembers() if member.isfile() and "/res/" not in f"/{member.name}"]
            archive.extractall(target / entry["to"], members=files, filter="data")
    tools = PINS["build_tools"]
    data = checked((downloads / tools["file"]).read_bytes(), tools["sha256"], tools["file"])
    program = Path(tools["member"])
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for member in archive.namelist():
            if member == tools["member"] or member.startswith(f"{program.parent.as_posix()}/lib64/"):
                archive.extract(member, target)
    (target / program.parent).rename(target / "tools")
    (target / "tools" / program.name).chmod(0o755)


def main() -> int:
    match sys.argv[1:]:
        case ["fetch", downloads]:
            fetch(Path(downloads))
        case ["unpack", downloads, target]:
            unpack(Path(downloads), Path(target))
        case _:
            print(__doc__, file=sys.stderr)
            return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
