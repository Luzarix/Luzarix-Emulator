# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Installs a folder of release assets through `luz-fetch`, the download code of the service (ADR 0028).

The folder is served on this computer the way GitHub serves a release: `latest/download/<asset>` redirects to
`download/v<release>/<asset>`, and a `Range` is answered. The example `pull` of `luz-fetch` installs every pack.
"""

from __future__ import annotations

import json
import shutil
import subprocess
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

VMM = Path(__file__).resolve().parents[2] / "vmm"
LATEST, DOWNLOAD = "/releases/latest/download/", "/releases/download/"
BLOCK = 1024 * 1024


def handler(folder: Path, release: str) -> type[BaseHTTPRequestHandler]:
    class Handler(BaseHTTPRequestHandler):
        def do_GET(self) -> None:  # noqa: N802 (the name http.server calls)
            if self.path.startswith(LATEST):
                self.send_response(302)
                self.send_header("Location", f"{DOWNLOAD}v{release}/{self.path.removeprefix(LATEST)}")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
            name = self.path.removeprefix(f"{DOWNLOAD}v{release}/")
            path = folder / name
            if "/" in name or not path.is_file():
                self.send_error(404)
                return
            self.send_file(path)

        def send_file(self, path: Path) -> None:
            size, start = path.stat().st_size, 0
            asked = self.headers.get("Range", "")
            if asked.startswith("bytes=") and asked.endswith("-"):
                start = min(int(asked[6:-1]), size)
            self.send_response(206 if asked else 200)
            if asked:
                self.send_header("Content-Range", f"bytes {start}-{size - 1}/{size}")
            self.send_header("Content-Length", str(size - start))
            self.end_headers()
            with path.open("rb") as file:
                file.seek(start)
                shutil.copyfileobj(file, self.wfile, BLOCK)

        def log_message(self, format: str, *args) -> None:  # noqa: A002 (the base class's name)
            pass

    return Handler


def install(assets: Path, target: Path, keys: list[str]) -> list[str]:
    """Installs every pack of `assets` under `target`, trusting `keys`; one line per pack, or the error."""
    release = json.loads((assets / "catalog.json").read_text(encoding="utf-8"))["release"]
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler(assets, release))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        source = f"http://127.0.0.1:{server.server_address[1]}/releases"
        command = ["cargo", "run", "--quiet", "--locked", "-p", "luz-fetch", "--example", "pull", "--",
                   source, str(target.resolve()), *keys]
        done = subprocess.run(command, cwd=VMM, capture_output=True, text=True, encoding="utf-8", check=False)
    finally:
        server.shutdown()
        server.server_close()
    if done.returncode:
        raise SystemExit(f"the assets do not install:\n{done.stderr.strip()}")
    return done.stdout.splitlines()
