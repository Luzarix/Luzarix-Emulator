# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Small previews of the brand wallpapers for the device cards (`src/assets/wallpapers/<variant>.webp`).

The device's real wallpaper comes from its image (`rom/packages/luzarix-wallpapers`); these previews only show
which variant a device got. Source: the 720x1280 exports of the brand wallpapers, `<source>/<variant>/` (default
`<dev root>/brand/wallpaper`, ADR 0025).

Usage: python scripts/build_wallpaper_thumbs.py [SOURCE_DIR]
"""

from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT.parents[1] / "tools"))
from devroot import dev_path  # noqa: E402

SOURCE = Path(sys.argv[1]) if len(sys.argv) > 1 else dev_path("brand", "wallpaper")
OUT = ROOT / "src" / "assets" / "wallpapers"
SIZE = (270, 480)


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    made = []
    for export in sorted(SOURCE.glob("*/luzarix-*-720x1280.png")):
        variant = export.parent.name
        with Image.open(export) as picture:
            picture.convert("RGB").resize(SIZE, Image.LANCZOS).save(OUT / f"{variant}.webp", "WEBP", quality=88, method=6)
        made.append(variant)
    print(f"{len(made)} previews: {', '.join(made)}")
    return 0 if made else 1


if __name__ == "__main__":
    sys.exit(main())
