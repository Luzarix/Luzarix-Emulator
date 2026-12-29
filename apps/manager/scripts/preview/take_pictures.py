# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Pictures of the Manager's interface with prepared data, without the program, the service or a window.

    npm run build
    python scripts/preview/take_pictures.py --out FOLDER [--only devices] [--size 1180x760] [--scale 1.5]

Needs Python's `playwright` with its Chromium. The built page (`dist`) is given to a headless browser file by file, so no
server runs; `stand_in.js` answers in Tauri's place with a scene of `scenes*.js`; `views.py`
names the views. Each view also reports texts that do not
fit and what the console said. Nothing here gets into the program."""

from __future__ import annotations

import argparse
import mimetypes
import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

from views import VIEWS

HERE = Path(__file__).resolve().parent
DEVICE_WINDOW = "452x836"
ADDRESS = "http://manager.invalid/"
CUT = """() => [...document.querySelectorAll('body *')].filter(e => e.childElementCount === 0 && e.innerText
  && e.clientWidth > 1 && e.scrollWidth > e.clientWidth + 1).map(e => e.innerText.slice(0, 60))"""


def serve(dist: Path):
    def answer(route) -> None:
        name = route.request.url.removeprefix(ADDRESS).split("?")[0] or "index.html"
        file = dist / name
        if not route.request.url.startswith(ADDRESS) or not file.is_file():
            route.abort()
            return
        route.fulfill(body=file.read_bytes(), content_type=mimetypes.guess_type(file.name)[0] or "application/octet-stream")
    return answer


def take(browser, dist: Path, name: str, options: argparse.Namespace) -> list[str]:
    scene, before = VIEWS[name]
    # The window of a device has the device's proportions, not the Manager's size.
    size = DEVICE_WINDOW if name.startswith("window-") else options.size
    width, height = (int(part) for part in size.split("x"))
    context = browser.new_context(viewport={"width": width, "height": height}, device_scale_factor=options.scale)
    context.set_default_timeout(4000)
    context.route("**/*", serve(dist))
    context.add_init_script(f"window.__sceneName = {scene!r};")
    for script in ("scenes.js", "scenes_more.js", "scenes_proxies.js", "stand_in.js"):
        context.add_init_script(path=HERE / script)
    page = context.new_page()
    said: list[str] = []
    page.on("console", lambda message: said.append(message.text) if message.type in ("error", "warning") else None)
    page.on("pageerror", lambda error: said.append(str(error)))
    try:
        page.goto(ADDRESS, timeout=30000)
        page.wait_for_timeout(500)
        if before:
            before(page)
        page.wait_for_timeout(options.wait)
        page.screenshot(path=options.out / f"{name}.png")
        said += [f"cut: {text}" for text in page.evaluate(CUT)]
    except Exception as error:  # noqa: BLE001 - the other views are still wanted
        said.append(str(error).splitlines()[0])
    context.close()
    return said


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--dist", type=Path, default=HERE.parents[1] / "dist")
    parser.add_argument("--only", default="*", help="views by name, separated by commas; a * at the end takes all that begin so")
    parser.add_argument("--size", default="1180x760")
    parser.add_argument("--scale", type=float, default=1)
    parser.add_argument("--wait", type=int, default=900, help="milliseconds before the picture")
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    mimetypes.add_type("text/javascript", ".js")
    mimetypes.add_type("font/woff2", ".woff2")
    parts = options.only.split(",")
    wanted = [name for name in VIEWS if any(name.startswith(part.rstrip("*")) if part.endswith("*") else name == part for part in parts)]
    trouble = 0
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        for name in wanted:
            said = take(browser, options.dist, name, options)
            trouble += bool(said)
            print(f"{name}: {'ok' if not said else said}", flush=True)
        browser.close()
    return int(trouble > 0)


if __name__ == "__main__":
    sys.exit(main())
