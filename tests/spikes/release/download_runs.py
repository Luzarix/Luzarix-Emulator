# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What `download_check.py` works with: a service on an empty data folder, and a pull that is watched while it runs."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "clients" / "python"))
from luzarix_emulator import ApiError, Client  # noqa: E402

from release_server import ReleaseServer  # noqa: E402

HIDDEN = 0x08000000                                  # CREATE_NO_WINDOW
STAGES = ["manifest", "download", "unpack", "install"]


class FirstRun:
    """A service on an empty data folder and the release it downloads from."""

    def __init__(self, options: argparse.Namespace, root: Path):
        self.root, self.programs = root, options.programs
        self.server = ReleaseServer(options.assets)
        self.key = (options.assets / "REHEARSAL.pub").read_text(encoding="utf-8").strip()
        (root / "config").mkdir(parents=True)
        self.download_from(self.server.source, self.key)
        os.environ.update(LUZD_DATA_DIR=str(root / "data"), LUZD_CONFIG_DIR=str(root / "config"),
                          LUZD_ENDPOINT=rf"\\.\pipe\luzarix-emulator-download-{os.getpid()}")
        os.environ.pop("LUZARIX_EMULATOR_RUNTIME", None)
        self.process = subprocess.Popen([str(options.programs / "luzd.exe"), "--quiet-ms", "1800000"],
                                        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                        creationflags=HIDDEN)
        self.client = Client.connect("download-check/1", ["pull.progress"], start=False, timeout=30)

    def download_from(self, source: str, key: str) -> None:
        settings = {"download": {"source": source, "trusted_keys": [key]}}
        (self.root / "config" / "settings.json").write_text(json.dumps(settings), encoding="utf-8")

    def item(self, kind: str) -> dict:
        return next(item for item in self.client.catalog_list()["items"] if item["kind"] == kind)

    def problems(self) -> set[str]:
        return {problem["id"] for problem in self.client.call("service.info").get("problems", [])}

    def luzctl(self, *words: str) -> str:
        """What the command line tells a person."""
        done = subprocess.run([str(self.programs / "luzctl.exe"), *words], capture_output=True, timeout=60,
                              creationflags=HIDDEN)
        return (done.stdout + done.stderr).decode("utf-8", "replace").strip()

    def end(self) -> None:
        try:
            self.client.call("service.shutdown", {"stop_devices": True})
        except ApiError:
            pass
        try:
            self.process.wait(30)
        except subprocess.TimeoutExpired:
            self.process.kill()
        self.server.stop()


class Pull:
    """A pull in its own thread: its events, and its result or refusal."""

    def __init__(self, run: FirstRun, item: dict):
        self.events, self.result, self.error = [], None, None
        self.name = f"{item['id']}@{item['version']}"
        self.thread = threading.Thread(target=self._work, args=(run.client, item), daemon=True)
        self.thread.start()

    def _work(self, client: Client, item: dict) -> None:
        try:
            self.result = (client.runtime_pull(on_progress=self.events.append) if item["kind"] == "runtime"
                           else client.image_pull(item["id"], on_progress=self.events.append))
        except ApiError as error:
            self.error = error

    def wait_for(self, bytes_done: int) -> None:
        ends = time.time() + 120
        while self.thread.is_alive() and time.time() < ends:
            if any(e["stage"] == "download" and e["bytes"] >= bytes_done for e in list(self.events)):
                return
            time.sleep(0.05)
        raise RuntimeError(f"{self.name}: never at {bytes_done} bytes; {self.error}")

    def done(self, limit: float = 900) -> "Pull":
        self.thread.join(limit)
        if self.thread.is_alive():
            raise TimeoutError(f"{self.name}: no end in {limit:.0f} s")
        return self

    def said(self) -> dict:
        return said(self.error) if self.error else {}

    def moved(self) -> bool:
        """Every stage once and in order, the bytes of each only going up to its total."""
        order = list(dict.fromkeys(event["stage"] for event in self.events))
        up = all(a["bytes"] <= b["bytes"] for a, b in zip(self.events, self.events[1:]) if a["stage"] == b["stage"])
        return order == STAGES and up and all(e["bytes"] <= e["total"] for e in self.events)


def said(error: ApiError) -> dict:
    return {"kind": error.kind, "message": error.message, "detail": error.detail}


def refusal(call) -> dict:
    try:
        call()
    except ApiError as error:
        return said(error)
    return said(ApiError("", "accepted"))
