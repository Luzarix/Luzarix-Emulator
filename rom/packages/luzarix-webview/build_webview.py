# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds the package of the `webview` layer (ADR 0015): Chromium's own WebView and browser of one pinned snapshot.

    python build_webview.py --arch x86_64|arm64 [--cache DIR] [--out DIR]

`webview.json` pins, per architecture, the snapshot (`chromium-browser-snapshots` object, Chromium revision) with the
SHA-256 of the archive and of the two APKs taken from it. The archive is downloaded into `--cache` when it is not
there (and checked either way); the package folder written to `--out` is what `lea/1` `layers.add` makes a layer of:

- `product/app/webview/webview.apk` — `com.android.webview`, the image's provider renewed (the layer's file takes the
  place of the image's; the provider list stays);
- `product/app/Chromium/Chromium.apk` — the browser (`org.chromium.chrome`), with `--with-browser` only: its own GPU
  process does not run on the software graphics of phase A (it comes with the GPU stage A9, ADR 0015);
- `product/etc/luzarix-webview/NOTICE` — what it is, where its sources are, Chromium's licence.

Renewing: pick the snapshot at or right after the Stable milestone's `main` branch position (chromiumdash
`fetch_releases`, channel Stable, platform Android), write it into `webview.json` with `--pin`, run the checks of
ADR 0015.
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

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
PINS = HERE / "webview.json"
BUCKET = "https://storage.googleapis.com/chromium-browser-snapshots"
APKS = {"webview": "SystemWebView.apk", "browser": "ChromePublic.apk"}
TARGETS = {"webview": "product/app/webview/webview.apk", "browser": "product/app/Chromium/Chromium.apk"}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(4 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def archive_path(cache: Path, arch: str, pin: dict) -> Path:
    path = cache / f"{arch}-{pin['revision']}.zip"
    if not path.is_file():
        url = f"{BUCKET}/{pin['object']}"
        print(f"downloading {url}", flush=True)
        partial = path.with_suffix(".part")
        with urllib.request.urlopen(url, timeout=120) as answer, partial.open("wb") as out:
            shutil.copyfileobj(answer, out, 4 << 20)
        partial.rename(path)
    return path


def apk_entry(archive: zipfile.ZipFile, name: str) -> str:
    found = [entry for entry in archive.namelist() if entry.endswith(f"/apks/{name}")]
    if len(found) != 1:
        raise SystemExit(f"{name}: {len(found)} entries in the archive")
    return found[0]


def notice(arch: str, pin: dict, snapshot: dict) -> str:
    return (f"Chromium WebView and browser ({arch}) of the `webview` layer of Luzarix Emulator.\n"
            f"Chromium revision {pin['revision']} (main@{{#{pin['revision']}}}, {pin['git_revision']}), built by The"
            f" Chromium Authors: {BUCKET}/{pin['object']}\n"
            f"Sources: https://chromium.googlesource.com/chromium/src/+/{pin['git_revision']}\n"
            f"Stable milestone it follows: {snapshot['stable']} (branch position {snapshot['branch_position']}).\n"
            "Licence: BSD-3-Clause (below); the licences of its third-party parts: chrome://credits in the browser.\n\n"
            + (HERE / "LICENSE.chromium").read_text(encoding="utf-8"))


def build(arch: str, cache: Path, out: Path, with_browser: bool = False) -> dict:
    pins = json.loads(PINS.read_text(encoding="utf-8"))
    pin = pins["builds"][arch]
    cache.mkdir(parents=True, exist_ok=True)
    path = archive_path(cache, arch, pin)
    if pin.get("archive_sha256") and sha256(path) != pin["archive_sha256"]:
        raise SystemExit(f"{path}: SHA-256 differs from webview.json")
    shutil.rmtree(out, ignore_errors=True)
    found = {}
    with zipfile.ZipFile(path) as archive:
        for role, name in APKS.items():
            if role == "browser" and not with_browser:
                continue
            target = out / TARGETS[role]
            target.parent.mkdir(parents=True, exist_ok=True)
            with archive.open(apk_entry(archive, name)) as source, target.open("wb") as copy:
                shutil.copyfileobj(source, copy, 4 << 20)
            found[role] = sha256(target)
            expected = pin.get(f"{role}_sha256")
            if expected and found[role] != expected:
                raise SystemExit(f"{name}: SHA-256 differs from webview.json")
    notices = out / "product/etc/luzarix-webview"
    notices.mkdir(parents=True)
    (notices / "NOTICE").write_text(notice(arch, pin, pins), encoding="utf-8", newline="\n")
    return {"archive_sha256": sha256(path), **{f"{role}_sha256": digest for role, digest in found.items()}}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--arch", choices=("x86_64", "arm64"), required=True)
    parser.add_argument("--cache", type=Path, default=dev_path("downloads", "chromium"))
    parser.add_argument("--out", type=Path)
    parser.add_argument("--pin", action="store_true", help="write the digests found into webview.json")
    parser.add_argument("--with-browser", action="store_true", help="also the browser (needs the GPU stage A9)")
    args = parser.parse_args()
    out = args.out or dev_path("build", f"luzarix-webview-{args.arch}")
    digests = build(args.arch, args.cache, out, args.with_browser)
    if args.pin:
        pins = json.loads(PINS.read_text(encoding="utf-8"))
        pins["builds"][args.arch].update(digests)
        PINS.write_bytes((json.dumps(pins, indent=2) + "\n").encode("utf-8"))
    print(json.dumps({"out": str(out), **digests}, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
