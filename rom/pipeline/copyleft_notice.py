# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What an image has under a licence that asks for its source, and `copyleft.json` does not name.

    adb pull /system/etc/NOTICE.xml.gz system.xml.gz      # the same of system_ext, product, vendor
    python copyleft_notice.py system.xml.gz ...

Reads the notices Android's build writes into each partition. Run it for every new source image, before its release: exit
code 1 and the names when something is missing. The APEX files have notices of their own (`assets/NOTICE.html.gz`), which
do not say whose text is whose: what only they have (`libcore`, `libfuse`) is in the list by hand.
"""

from __future__ import annotations

import gzip
import json
import re
import sys
from collections import defaultdict
from pathlib import Path

LIST = Path(__file__).with_name("copyleft.json")
COPYLEFT = re.compile(r"GNU\s+(LESSER\s+|LIBRARY\s+)?GENERAL\s+PUBLIC\s+LICENSE|Mozilla\s+Public\s+License"
                      r"|Eclipse\s+Public\s+License|COMMON\s+DEVELOPMENT\s+AND\s+DISTRIBUTION", re.IGNORECASE)
TEXT = re.compile(r'<file-content contentId="([^"]+)">(.*?)</file-content>', re.DOTALL)
FILE = re.compile(r'<file-name contentId="([^"]+)" lib="([^"]*)">([^<]*)</file-name>')


def found(notice: str) -> dict[str, set[str]]:
    """The files of a partition by the name of the component whose notice has a copyleft text."""
    texts = {ident for ident, text in TEXT.findall(notice) if COPYLEFT.search(text)}
    files: dict[str, set[str]] = defaultdict(set)
    for ident, component, file in FILE.findall(notice):
        if ident in texts:
            files[component].add(file)
    return files


def missing(components: dict[str, set[str]], listed: dict) -> dict[str, set[str]]:
    """Those the list does not know; the notice adds a version to some names (`iptables_v1.8.11`)."""
    known = [*listed["only_mentioned"], *(name for archive in listed["archives"] for name in archive.get("notice", []))]
    return {component: files for component, files in components.items()
            if not any(component == name or component.startswith(f"{name}_v") for name in known)}


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    listed, unknown = json.loads(LIST.read_text(encoding="utf-8")), 0
    for path in map(Path, sys.argv[1:]):
        components = found(gzip.decompress(path.read_bytes()).decode("utf-8"))
        lacking = missing(components, listed)
        unknown += len(lacking)
        print(f"{path.name}: {len(components)} components with a copyleft text, {len(lacking)} not in {LIST.name}")
        for component, files in sorted(lacking.items()):
            print(f"  {component}: {', '.join(sorted(files)[:3])}{' ...' if len(files) > 3 else ''}")
    return int(unknown > 0)


if __name__ == "__main__":
    sys.exit(main())
