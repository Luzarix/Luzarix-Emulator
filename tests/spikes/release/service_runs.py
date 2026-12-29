# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What `failure_check.py` and `rights_check.py` share: a service that can end and start again on the same data, the
processes of a device, events to wait for, and the report."""

from __future__ import annotations

import json
import os
import subprocess
import threading
import time
import traceback
from pathlib import Path

import psutil

import image_check
from block_check import HIDDEN, ApiError, Client


class Service(image_check.Service):
    """A `luzd` of its own that may be ended and started again."""

    def __init__(self, options, root: Path, events: tuple, settings: dict | None = None):
        self.options, self.root, self.events = options, root, events
        (root / "config").mkdir(parents=True)
        # Nothing here downloads: the address is nobody's.
        written = {"runtime_exe": str(options.programs / "luzvm.exe"), "crosvm": str(options.pack / "crosvm.exe"),
                   "images_dir": str(options.images), "download": {"source": "http://127.0.0.1:9/releases"},
                   **(settings or {})}
        (root / "config" / "settings.json").write_text(json.dumps(written), encoding="utf-8")
        os.environ.update(LUZD_DATA_DIR=str(root / "data"), LUZD_CONFIG_DIR=str(root / "config"),
                          LUZD_ENDPOINT=rf"\\.\pipe\luzarix-emulator-check-{os.getpid()}")
        self.start()

    def start(self) -> None:
        self.process = subprocess.Popen([str(self.options.programs / "luzd.exe"), "--quiet-ms", "1800000"],
                                        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                        creationflags=HIDDEN)
        self.client = Client.connect("release-check/1", self.events, start=False, timeout=30)

    def kill(self) -> None:
        """Ends `luzd` alone, as a crash would."""
        self.process.kill()
        self.process.wait(10)


def family(folder: Path) -> list[psutil.Process]:
    """The runtime whose device lies in or below `folder`, and every process it started."""
    for process in psutil.process_iter(["name", "cmdline"]):
        if process.info["name"] == "luzvm.exe" and str(folder).lower() in " ".join(process.info["cmdline"] or []).lower():
            return [process, *process.children(recursive=True)]
    return []


def alive(processes: list[psutil.Process]) -> list[psutil.Process]:
    """Those that still run; a process id used again is another process."""
    return [process for process in processes if process.is_running()]


def inside(folder: Path) -> list[str]:
    return sorted(str(path.relative_to(folder)) for path in folder.rglob("*")) if folder.is_dir() else []


def whole(expect: dict) -> bool:
    return all(expect.values())


def forget_events(client: Client) -> None:
    while client.next_event(0) is not None:
        pass


def wait_event(client: Client, name: str, fits, limit: float) -> dict | None:
    """The first event `name` that fits. An event of a device can be named by its own name."""
    ends = time.time() + limit
    while time.time() < ends:
        found = client.next_event(max(0.01, ends - time.time()))
        if found is None:
            return None
        method, params = found
        if method == "device.event" and params["event"] == name:
            method, params = name, params["params"]
        if method == name and fits(params):
            return params
    return None


class Preparing(threading.Thread):
    """`images.prepare` in the background, on a connection of its own."""

    def __init__(self, service: Service):
        super().__init__(daemon=True)
        self.service, self.ended = service, "no answer"
        self.client = Client.connect("release-check-prepares/1", ("image.prepare_progress",), start=False, timeout=30)
        self.start()

    def run(self) -> None:
        try:
            self.client.call("images.prepare", {"image": self.service.options.image}, timeout=1200)
            self.ended = "done"
        except ApiError as error:
            self.ended = error.kind

    def booting(self) -> bool:
        """Android itself is starting."""
        return wait_event(self.client, "image.prepare_progress", lambda e: e["stage"] == "boot" and e["percent"] >= 20,
                          120) is not None

    def result(self, limit: float) -> str:
        self.join(limit)
        return self.ended


def report(root: Path, checks: dict, options, subject, service: Service) -> int:
    """Runs the checks one after another, writes `report.json` after each, ends the service. 1 when one failed."""
    found: dict = {}
    for name, check in checks.items():
        if options.only and name not in options.only:
            continue
        began = time.time()
        try:
            found[name] = check(subject)
            found[name]["ok"] = whole(found[name]["expect"])
        except Exception as error:  # the next check still says something
            found[name] = {"ok": False, "error": f"{type(error).__name__}: {error}", "at": traceback.format_exc()[-900:]}
        found[name]["seconds"] = round(time.time() - began, 1)
        (root / "report.json").write_text(json.dumps({"checks": found}, indent=1, ensure_ascii=False), encoding="utf-8")
        print(name, json.dumps(found[name], ensure_ascii=False), flush=True)
    if not options.keep:
        service.end()
    return int(not all(check["ok"] for check in found.values()))
