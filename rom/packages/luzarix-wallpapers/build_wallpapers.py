# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds the image's wallpaper set from the brand export (Pillow).

Input: `<source>/<variant>/luzarix-<variant>-<W>x<H>.png` (default source `<dev root>/brand/wallpaper`) — five variants,
each drawn for every screen size (the composition is laid out per screen, not cropped). Output, one file per
variant and size, named as Android's default-wallpaper-by-device-colour mechanism expects them:

    <out>/image/default_wallpaper_<variant>_<W>x<H>     WebP, quality 98, sharp RGB→YUV (keeps the grain)
    <out>/wallpapers.json                                variants, the calm ones, sizes, digests

The image pipeline puts `image/` at `/product/wallpaper/image/` (`build_image.py --wallpapers`); a device
shows the file `ro.boot.hardware.color` names (`luzvm` picks it). WebP instead of the PNGs:
~7 MB for the whole set instead of ~93 MB, no visible difference on the device.

Usage: python build_wallpapers.py [--source DIR] [OUT_DIR]   (default <dev root>/build/luzarix-wallpapers)
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import sys
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

SOURCE = dev_path("brand", "wallpaper")        # the brand export (not in this repository: TRADEMARKS.md)
OUT = dev_path("build", "luzarix-wallpapers")
EXPORT_NAME = re.compile(r"^luzarix-(?P<variant>[a-z0-9]+)-(?P<width>\d+)x(?P<height>\d+)\.png$")
FILE_PREFIX = "default_wallpaper_"
QUALITY = 98
# The others are drawings that meet the icons of the home screen: a device has them only when its owner asks.
CALM = ("aurora", "eclipse", "horizon")


def device_color(variant: str, width: int, height: int) -> str:
    """The value of `ro.boot.hardware.color` that selects this wallpaper."""
    return f"{variant}_{width}x{height}"


def exports(source: Path) -> list[tuple[str, int, int, Path]]:
    found = []
    for path in sorted(source.glob("*/luzarix-*.png")):
        match = EXPORT_NAME.match(path.name)
        if match and match["variant"] == path.parent.name:
            found.append((match["variant"], int(match["width"]), int(match["height"]), path))
    return found


def build(source: Path, out: Path) -> dict:
    found = exports(source)
    if not found:
        raise SystemExit(f"no wallpapers in {source}")
    variants = sorted({variant for variant, *_ in found})
    sizes = sorted({(width, height) for _, width, height, _ in found})
    missing = [(v, s) for v in variants for s in sizes if not any(f[0] == v and f[1:3] == s for f in found)]
    if missing:
        raise SystemExit(f"every variant needs every size; missing {missing[:5]}")
    image_dir = out / "image"
    shutil.rmtree(image_dir, ignore_errors=True)
    image_dir.mkdir(parents=True)
    files = {}
    for variant, width, height, path in found:
        target = image_dir / (FILE_PREFIX + device_color(variant, width, height))
        with Image.open(path) as picture:
            picture.convert("RGB").save(target, "WEBP", quality=QUALITY, method=6, use_sharp_yuv=True)
        files[target.name] = hashlib.sha256(target.read_bytes()).hexdigest()
    catalog = {"luz_wallpapers": 1, "format": "webp", "variants": variants,
               "calm": [variant for variant in variants if variant in CALM], "sizes": [list(size) for size in sizes], "files": files}
    (out / "wallpapers.json").write_text(json.dumps(catalog, indent=2) + "\n", encoding="utf-8")
    return catalog


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--source", type=Path, default=SOURCE)
    parser.add_argument("out", type=Path, nargs="?", default=OUT)
    args = parser.parse_args()
    catalog = build(args.source, args.out)
    size = sum((args.out / "image" / name).stat().st_size for name in catalog["files"])
    print(f"{len(catalog['files'])} wallpapers ({', '.join(catalog['variants'])}), {size / 2**20:.1f} MB: {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
