# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A release served on this computer as GitHub serves one, with the troubles of a real network: a slow line, other bytes
under an asset's name, a server that goes away in the middle and comes back at the same address."""

from __future__ import annotations

import json
import socket
import sys
import threading
import time
from http.server import ThreadingHTTPServer
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "tools" / "release"))
import asset_catalog  # noqa: E402
import asset_check  # noqa: E402
import asset_signing  # noqa: E402

BLOCK = 256 * 1024
RELEASE = "0.1.0"


class _Listener(ThreadingHTTPServer):
    daemon_threads = True

    def handle_error(self, request, client_address) -> None:
        """A client that went away (a cancel) is not worth a traceback."""


class ReleaseServer:
    """The folder `assets` at `source`; `sent` counts the bytes of every asset, `asked` keeps the ranges."""

    def __init__(self, assets: Path):
        self.assets, self.port = assets, 0
        self.bytes_per_second: float | None = None
        self.other_bytes: dict[str, bytes] = {}
        self.sent: dict[str, int] = {}
        self.asked: list[tuple[str, int]] = []
        self.lines: list[socket.socket] = []
        self.start()

    @property
    def source(self) -> str:
        return f"http://127.0.0.1:{self.port}/releases"

    def start(self) -> None:
        self.listener = _Listener(("127.0.0.1", self.port), self._handler())
        self.port = self.listener.server_address[1]
        threading.Thread(target=self.listener.serve_forever, daemon=True).start()

    def stop(self) -> None:
        """Gone at once: no new connections, the running ones cut."""
        self.listener.shutdown()
        self.listener.server_close()
        for line in self.lines:
            try:
                line.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
        self.lines.clear()

    def forget(self) -> None:
        self.sent, self.asked = {}, []

    def packs_sent(self) -> int:
        """Bytes of pack files; the catalog, manifests and signatures are not counted."""
        return sum(size for name, size in self.sent.items() if not name.endswith((".json", ".minisig")))

    def _handler(self) -> type:
        server = self

        class Handler(asset_check.handler(self.assets, RELEASE)):
            def setup(self) -> None:
                super().setup()
                server.lines.append(self.connection)

            def send_file(self, path: Path) -> None:
                other = server.other_bytes.get(path.name)
                size, start = len(other) if other is not None else path.stat().st_size, 0
                asked = self.headers.get("Range", "")
                if asked.startswith("bytes=") and asked.endswith("-"):
                    start = min(int(asked[6:-1]), size)
                server.asked.append((path.name, start))
                self.send_response(206 if asked else 200)
                if asked:
                    self.send_header("Content-Range", f"bytes {start}-{size - 1}/{size}")
                self.send_header("Content-Length", str(size - start))
                self.end_headers()
                if other is not None:
                    self.wfile.write(other[start:])
                    return
                with path.open("rb") as file:
                    file.seek(start)
                    while data := file.read(BLOCK):
                        self.wfile.write(data)
                        server.sent[path.name] = server.sent.get(path.name, 0) + len(data)
                        if server.bytes_per_second:
                            time.sleep(len(data) / server.bytes_per_second)

        return Handler


def pack_larger_than_the_disk(folder: Path) -> tuple[Path, str]:
    """A small signed release whose one image says it is a pebibyte once unpacked; its assets and the key it needs."""
    built, assets = folder / "built", folder / "assets"
    built.mkdir(parents=True)
    (built / "super.img").write_bytes(b"0" * 100_000)
    entry = {"path": "super.img", "role": "super", "url": "https://example.invalid/super.img",
             "sha256": asset_catalog.sha256(built / "super.img"), "size_bytes": 100_000}
    pack = {"luz_pack": "1.1", "id": "android-17-x86_64-large", "kind": "image", "version": "1.0.0",
            "description": "Larger than any disk", "platform": {"arch": "x86_64"},
            "lvb": {"major": 1, "minor_min": 1, "minor_max": 1}, "requires": {"runtime": "0.1.0"},
            "android": {"version": "17", "api_level": 37, "variant": "none", "signed_with": "nothing",
                        "source": {"branch": "none", "target": "none", "build_id": "0"}},
            "files": [entry], "licenses": [{"spdx": "Apache-2.0", "components": ["nothing"]}]}
    for path, role in (("kernel", "kernel"), ("initramfs", "initramfs")):
        (built / path).write_bytes(b"1" * 5000)
        pack["files"].append({**entry, "path": path, "role": role, "url": f"https://example.invalid/{path}",
                              "sha256": asset_catalog.sha256(built / path), "size_bytes": 5000})
    (built / "pack.json").write_text(json.dumps(pack), encoding="utf-8")
    path = asset_catalog.make_pack(built, assets, release=RELEASE, level=1, threads=1)
    manifest = json.loads(path.read_text(encoding="utf-8"))
    manifest["files"][0]["size_bytes"] = 1 << 50
    asset_catalog.write_json(path, manifest)
    signer = asset_signing.rehearsal_signer()
    asset_catalog.make_catalog(assets, release=RELEASE, channel="dev", signer=signer, trusted=[signer.public_line],
                               rehearsal=True)
    return assets, signer.public_line


def differing_files(installed: Path) -> list[str]:
    """The files of an installed pack that are not the ones its manifest names."""
    pack = json.loads((installed / "pack.json").read_text(encoding="utf-8"))
    return [entry["path"] for entry in pack["files"]
            if not (installed / entry["path"]).is_file()
            or asset_catalog.sha256(installed / entry["path"]) != entry["sha256"]]
