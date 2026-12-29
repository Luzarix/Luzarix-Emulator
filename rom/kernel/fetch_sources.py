# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Downloads the sources of the Luzarix guest kernel (``sources.json``) as gitiles archives.

    python rom/kernel/fetch_sources.py OUT_DIR [LIST]

Runs where the network is (the build WSL may have none): each archive of ``sources.json`` is fetched once into
OUT_DIR; ``build_kernel.sh`` then reads OUT_DIR from WSL. Only the subfolders the build needs are fetched
(one clang of the prebuilt set, one Rust), so the whole set is about 1.5 GB instead of the Kleaf checkout's tens.

LIST is another list of the same form: `rom/pipeline/copyleft.json` names what else a release has to publish the
source of. An archive with a `base` of its own comes from there. `rom/packages/luzarix-look/apps.json` is read too: the
sources of its apps under the GPL, from GitHub.
"""

from __future__ import annotations

import json
import sys
import urllib.request
from pathlib import Path

SOURCES = Path(__file__).with_name("sources.json")


def of_apps(apps: list[dict]) -> list[dict]:
    """The archives of the apps that ask for their source to be published; `source` ends with the revision."""
    return [{"file": f"app-{app['name'].lower()}-{app['version']}.tar.gz", "project": app["package"],
             "revision": app["source"].rsplit("/", 1)[1], "url": app["source"].replace("/tree/", "/archive/") + ".tar.gz"}
            for app in apps if app["spdx"].startswith("GPL")]


def url(base: str, archive: dict) -> str:
    if "url" in archive:
        return archive["url"]
    path, base = archive["path"], archive.get("base", base)
    tail = f"{archive['revision']}/{path}.tar.gz" if path else f"{archive['revision']}.tar.gz"
    return f"{base}{archive['project']}/+archive/{tail}"


def main() -> int:
    if len(sys.argv) not in (2, 3):
        print(__doc__)
        return 2
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    listed = Path(sys.argv[2]) if len(sys.argv) == 3 else SOURCES
    sources = json.loads(listed.read_text(encoding="utf-8"))
    for archive in sources["archives"] if "archives" in sources else of_apps(sources["apps"]):
        target = out / archive["file"]
        if target.is_file() and target.stat().st_size > 0:
            print(f"have {target.name}")
            continue
        print(f"fetching {target.name} ({archive['project']} {archive['revision'][:12]})", flush=True)
        partial = target.with_suffix(".part")
        with urllib.request.urlopen(url(sources.get("base", ""), archive), timeout=600) as response, partial.open("wb") as f:
            while chunk := response.read(1 << 20):
                f.write(chunk)
        partial.replace(target)
        print(f"  {target.stat().st_size} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
