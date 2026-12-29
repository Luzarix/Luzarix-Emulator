# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Gathers the apps of a device: those of `apps.json`, and LuzarixLook.apk (the home screen's first arrangement and clock).

The apps are ready-made builds of open projects, as their authors sign them; each is downloaded once and has the pinned
SHA-256. One marked `resign` gets our signature: Chromium's open builds carry a test key that everybody has, and with it
anybody could make an update of the browser that Android takes. LuzarixLook.apk is built here (resources only; aapt2, apksig): Android's home screen asks a system app of the
phone's maker for its arrangement (`PARTNER_CUSTOMIZATION`), so the home screen itself stays as Google builds it. Tools and
keys as for `luzarix-overlays/build_overlays.py`; the pipeline puts the result into `/product/app` (`build_image.py --look`).

Usage: python build_look.py [OUT_DIR] [--cache DIR]
       (default <dev root>/build/luzarix-look and <dev root>/downloads/apps)
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sys
import urllib.request
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "luzarix-overlays"))
import build_overlays as overlays  # noqa: E402

SET = HERE / "apps.json"
LOOK = {"name": "LuzarixLook", "package": "com.luzarix.look"}
OUT = overlays.dev_path("build", "luzarix-look")
CACHE = overlays.dev_path("downloads", "apps")


def sha256(path: Path) -> str:
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def pinned(app: dict) -> str:
    """The SHA-256 of the APK itself; `sha256` is that of the download, which may be an archive with it."""
    return app.get("member_sha256", app["sha256"])


def fetch(app: dict, cache: Path) -> Path:
    """The app's APK in the cache, downloaded when it is not there."""
    apk = cache / f"{app['name']}-{app['version']}.apk"
    if apk.is_file() and sha256(apk) == pinned(app):
        return apk
    cache.mkdir(parents=True, exist_ok=True)
    download = apk.with_suffix(".part")
    with urllib.request.urlopen(app["url"], timeout=60) as source, download.open("wb") as target:
        shutil.copyfileobj(source, target, 1024 * 1024)
    if sha256(download) != app["sha256"]:
        download.unlink()
        raise SystemExit(f"{app['name']}: {app['url']} is not the pinned file")
    if "member" in app:
        with zipfile.ZipFile(download) as archive, archive.open(app["member"]) as source, apk.open("wb") as target:
            shutil.copyfileobj(source, target, 1024 * 1024)
        download.unlink()
        if sha256(apk) != pinned(app):
            raise SystemExit(f"{app['name']}: {app['member']} is not the pinned file")
    else:
        download.replace(apk)
    return apk


def build(out: Path, cache: Path) -> list[dict]:
    work = out / "work"
    shutil.rmtree(out, ignore_errors=True)
    work.mkdir(parents=True)
    classes = overlays.signer(work)
    signed = overlays.build_one(HERE, work, classes, work)
    signed.replace(out / f"{LOOK['name']}.apk")
    apps = json.loads(SET.read_text(encoding="utf-8"))["apps"]
    for app in apps:
        apk = out / f"{app['name']}.apk"
        if app.get("resign"):
            overlays.sign(classes, fetch(app, cache), apk)
        else:
            shutil.copyfile(fetch(app, cache), apk)
    shutil.rmtree(work)
    result = [LOOK, *apps]
    (out / SET.name).write_text(json.dumps({"luz_app_set": 1, "apps": result}, indent=2) + "\n", encoding="utf-8")
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("out", type=Path, nargs="?", default=OUT)
    parser.add_argument("--cache", type=Path, default=CACHE)
    args = parser.parse_args()
    apps = build(args.out, args.cache)
    size = sum((args.out / f"{app['name']}.apk").stat().st_size for app in apps)
    print(f"{len(apps)} apps, {size / 1e6:.0f} MB -> {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
