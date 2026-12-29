# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Draws the two pictures of the setup (`src-tauri/nsis/{sidebar,header}.bmp`) in the Manager's look: its night sky
with the lit horizon beside the first and the last page, the setup's icon above the pages between them.

    python scripts/setup_pictures.py        # needs Pillow; run it again when the icon changes
"""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

TAURI = Path(__file__).resolve().parents[1] / "src-tauri"
SIDEBAR, HEADER = (164, 314), (150, 57)  # the sizes NSIS shows at 100 %
DRAWN = 4  # drawn larger, then scaled down: smooth edges
SKY, HORIZON, PLANET, LIGHT = (10, 14, 34), (24, 46, 122), (16, 32, 96), (150, 178, 255)


def sidebar() -> Image.Image:
    width, height = (side * DRAWN for side in SIDEBAR)
    picture = Image.new("RGB", (width, height))
    draw = ImageDraw.Draw(picture)
    for y in range(height):
        part = (y / height) ** 1.6
        draw.line((0, y, width, y), fill=tuple(round(a + (b - a) * part) for a, b in zip(SKY, HORIZON)))
    radius, top = round(width * 1.5), round(height * 0.80)
    planet = (width // 2 - radius, top, width // 2 + radius, top + 2 * radius)
    for blur, wide in ((90, 36), (30, 14), (6, 4)):
        glow = Image.new("RGB", picture.size)
        ImageDraw.Draw(glow).ellipse(planet, outline=LIGHT, width=wide)
        picture = ImageChops.screen(picture, glow.filter(ImageFilter.GaussianBlur(blur)))
    shade = Image.new("L", picture.size)
    ImageDraw.Draw(shade).ellipse([side + (6 if n < 2 else -6) for n, side in enumerate(planet)], fill=235)
    picture.paste(PLANET, (0, 0), shade.filter(ImageFilter.GaussianBlur(4)))
    icon = app_icon(72 * DRAWN)
    picture.paste(icon, ((width - icon.width) // 2, 60 * DRAWN), icon)
    return picture.resize(SIDEBAR, Image.LANCZOS)


def header() -> Image.Image:
    picture = Image.new("RGB", HEADER, "white")
    icon = app_icon(37)
    picture.paste(icon, (12, 10), icon)
    return picture


def app_icon(size: int) -> Image.Image:
    return Image.open(TAURI / "icons" / "setup.ico").convert("RGBA").resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    for name, picture in {"sidebar": sidebar(), "header": header()}.items():
        picture.save(TAURI / "nsis" / f"{name}.bmp")
