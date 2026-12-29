# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Transfers that break off, for `failure_check.py`: cancelled, the device stopped in the middle, its disk full."""

from __future__ import annotations

import os
import re
import threading
import time

import device_checks
import service_runs
from block_check import ApiError, Device
from device_checks import MIB, until

DOWNLOAD = "/data/media/0/Download"


def parts(device: Device) -> list[str]:
    return [name for name in device.shell(f"su 0 ls -a {DOWNLOAD}").splitlines() if name.startswith(".luzarix-")]


def sessions(device: Device) -> list[str]:
    """Installations Android still waits for."""
    text = device.shell("dumpsys package installs")
    active = re.search(r"Active install sessions:(.*?)(?:\n\s*\n|\nFinalized|\Z)", text, re.S)
    return re.findall(r"Session (\d+)", active.group(1)) if active else ["no list of sessions"]


class Transfer(threading.Thread):
    """One transfer in the background."""

    def __init__(self, device: Device, method: str, name: str, mib: int):
        super().__init__(daemon=True)
        self.device, self.method, self.id, self.ended = device, method, f"{method}-{time.time_ns()}", "no answer"
        source = device.folder / name
        if not source.is_file() or source.stat().st_size != mib * MIB:
            source.write_bytes((b"PK" + os.urandom(MIB - 2)) * mib)
        self.files = {"file": str(source)} if method == "file.put" else {"files": [str(source)]}
        self.start()

    def run(self) -> None:
        params = {"device": self.device.id, "method": self.method, "params": {**self.files, "request": self.id}}
        try:
            self.device.client.call("device.call", params, timeout=600)
            self.ended = "done"
        except ApiError as error:
            self.ended = f"{error.kind} {error.detail or ''}".strip()

    def under_way(self) -> bool:
        """Some of it arrived, not all."""
        found = service_runs.wait_event(self.device.client, "device.event", lambda e: e["event"] == "transfer.progress"
                                        and e["params"]["id"] == self.id and 5 <= e["params"]["percent"] < 90, 60)
        return found is not None

    def result(self) -> str:
        self.join(60)
        return self.ended


def subscribe(device: Device) -> None:
    device.client.call("device.subscribe", {"device": device.id, "events": ["transfer.progress"]})


def cancelled(bench) -> dict:
    device, seen = bench.running(), {}
    subscribe(device)
    for method, name in (("file.put", "large.bin"), ("app.install", "large.apk")):
        transfer = Transfer(device, method, name, 768)
        began = transfer.under_way()
        device.call("transfer.cancel", {"id": transfer.id})
        seen[method] = {"under_way": began, "ended": transfer.result()}
    time.sleep(1)
    left, waiting = parts(device), sessions(device)
    after = [device_checks.files(device)["expect"], device_checks.install(device)["expect"]]
    return {**seen, "parts": left, "sessions": waiting, "after": after,
            "expect": {"cancelled": all(s["under_way"] and s["ended"] == "vm_state cancelled" for s in seen.values()),
                       "no part": not left, "no session": not waiting, "the next work": all(map(service_runs.whole, after))}}


def stopped_inside(bench) -> dict:
    """The device is stopped in the middle of a copy and an installation."""
    device = bench.running()
    subscribe(device)
    running = [Transfer(device, "file.put", "large.bin", 768), Transfer(device, "app.install", "large.apk", 768)]
    began = [transfer.under_way() for transfer in running]
    bench.service.stop(bench.info)
    ended = [transfer.result() for transfer in running]
    device = bench.running()
    until(lambda: device.call("agent.health")["connected"], 60)
    at_start = [parts(device), sessions(device)]
    cleared = until(lambda: not parts(device) and not sessions(device), 30)
    left, waiting = parts(device), sessions(device)
    after = [device_checks.files(device)["expect"], device_checks.install(device)["expect"]]
    return {"under_way": began, "ended": ended, "at_start": at_start, "cleared_after_s": cleared, "parts": left,
            "sessions": waiting, "after": after, "expect": {"both were under way": all(began), "both were told": "no answer" not in ended,
                                       "no part": not left, "no session": not waiting,
                                       "the next work": all(map(service_runs.whole, after))}}


def disk_full(bench) -> dict:
    device = bench.running()
    subscribe(device)
    fill = "/data/local/tmp/fill"

    def free() -> int:
        return int(device.shell("df -k /data | tail -1").split()[3]) // 1024

    def leave(mib: int, name: str) -> None:
        device.shell(f"su 0 fallocate -l {(free() - mib) * MIB} {fill}-{name}", 120)

    leave(300, "a")
    early = Transfer(device, "file.put", "large.bin", 768).result()
    device.shell(f"su 0 rm -f {fill}-a")
    leave(1100, "a")
    late = Transfer(device, "file.put", "large.bin", 768)
    began, room = late.under_way(), free()
    device.shell(f"su 0 sh -c 'n=0; while fallocate -l 16777216 {fill}-b$n; do n=$((n+1)); done; "
                 f"dd if=/dev/zero of={fill}-c bs=65536' 2>/dev/null", 300)
    ended, left, lowest = late.result(), parts(device), free()
    device.shell(f"su 0 sh -c 'rm -f {fill}-*'")
    after = device_checks.files(device)["expect"]
    return {"early": early, "under_way": began, "free_mib": [room, lowest], "late": ended, "parts": left, "after": after,
            "expect": {"refused at once": early == "resource", "ended for the disk": began and ended == "resource",
                       "no part": not left, "the next works": all(after.values())}}
