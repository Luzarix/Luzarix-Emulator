# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The service `luzd` with a real device (WU-API-02): lifecycle over lea/1 and a service restart while it runs.

    python tests/spikes/api/luzd_session.py --luzd PATH_TO_LUZD [--image IMAGE_ID] [--keep]

Runs `luzd` in a fresh data folder on its own endpoint (the user's own service is untouched), then: hello,
images.list, devices.create, devices.start, boot events until running, device.call, a kill of `luzd` while the
device runs and a second `luzd` that must adopt it (state running, LVMP calls work), devices.stop, devices.delete,
service.shutdown. The runtime and the images come from the checkout's `host/runtime/local.json` as in `luzd`.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ENDPOINT = os.environ.get("LUZD_ENDPOINT") or rf"\\.\pipe\luzarix-emulator-spike-{os.getpid()}"
EVENTS = ["device.added", "device.state", "device.boot_progress", "device.removed"]


class Session:
    """One lea/1 connection; answers and events read in order on one thread."""

    def __init__(self, client: str, timeout: float = 15, versions: tuple = ("1.0",)):
        deadline = time.time() + timeout
        while True:
            try:
                self.pipe = open(ENDPOINT, "r+b", buffering=0)
                break
            except OSError:
                if time.time() > deadline:
                    raise
                time.sleep(0.2)
        self.next_id, self.events, self.buffer, self.progress = 1, [], b"", 0
        self.hello = self.call("session.hello", {"client": client, "versions": list(versions), "events": EVENTS})

    def _line(self) -> dict:
        while b"\n" not in self.buffer:
            chunk = self.pipe.read(65536)
            if not chunk:
                raise EOFError("service closed the connection")
            self.buffer += chunk
        line, self.buffer = self.buffer.split(b"\n", 1)
        return json.loads(line)

    def call(self, method: str, params: dict | None = None) -> dict:
        request = {"jsonrpc": "2.0", "id": self.next_id, "method": method}
        if params is not None:
            request["params"] = params
        self.next_id += 1
        self.pipe.write((json.dumps(request) + "\n").encode())
        while True:
            message = self._line()
            if "id" not in message:
                self.events.append(message)
                continue
            if message["id"] != request["id"]:
                continue
            if "error" in message:
                raise RuntimeError(f"{method}: {message['error']}")
            return message["result"]

    def wait_state(self, state: str, timeout: float) -> dict:
        deadline = time.time() + timeout
        while time.time() < deadline:
            for event in list(self.events):
                self.events.remove(event)
                self.progress += event["method"] == "device.boot_progress"
                if event["method"] == "device.state" and event["params"]["state"] == state:
                    return event["params"]
                if event["method"] == "device.state" and event["params"].get("error"):
                    raise RuntimeError(f"device failed: {event['params']}")
            self.events.append(self._line())
        raise TimeoutError(f"no device.state {state}")


def start_luzd(luzd: Path, root: Path) -> subprocess.Popen:
    env = dict(os.environ, LUZD_DATA_DIR=str(root / "data"), LUZD_CONFIG_DIR=str(root / "config"),
               LUZD_ENDPOINT=ENDPOINT)
    if os.environ.get("LUZVM_EXE"):                      # the runtime to check (ADR 0027), else the service's choice
        (root / "config").mkdir(parents=True, exist_ok=True)
        settings = {"runtime_exe": os.environ["LUZVM_EXE"]}
        named = {"crosvm": "LUZ_CHECK_CROSVM", "images_dir": "LUZ_CHECK_IMAGES"}   # else the checkout's
        settings.update({key: os.environ[name] for key, name in named.items() if name in os.environ})
        (root / "config" / "settings.json").write_text(json.dumps(settings))
    # No inherited console handles: the device runtimes `luzd` starts would keep them open.
    return subprocess.Popen([str(luzd), "--quiet-ms", "600000"], env=env, stdin=subprocess.DEVNULL,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def control_through_service(cli: Session, ring_name: str) -> dict:
    """Taps, a key and text through `device.call`; frames from the ring the service named (never through it)."""
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "a4-frames"))
    from frame_ring_check import Ring  # noqa: E402  (the reader of docs/frames.md, ctypes)

    ring = Ring(ring_name)
    before = ring.published
    outcome = {}
    swipe = [{"action": "down", "pointer": 0, "x": 600, "y": 700}]
    swipe += [{"action": "move", "pointer": 0, "x": 600 - step * 50, "y": 700} for step in range(1, 10)]
    swipe += [{"action": "up", "pointer": 0, "x": 120, "y": 700}]
    calls = [("input.touch", {"events": swipe}), ("input.key", {"key": "KEY_HOME", "action": "press"}),
             ("input.text", {"text": "luzd"})]
    for method, params in calls:
        try:
            cli.call("device.call", {"device": "Spike phone", "method": method, "params": params})
            outcome[method] = "ok"
        except RuntimeError as error:
            outcome[method] = str(error)[:120]
    time.sleep(2)
    newest = ring.newest()
    outcome["frames_published"] = ring.published - before
    outcome["newest"] = None if newest is None else {k: newest[0][k] for k in ("frame", "width", "height")}
    return outcome


def kill_devices(root: Path) -> None:
    """Ends the runtimes still running under `root` (a failed run must not leave a VM behind)."""
    for run in (root / "data" / "devices").glob("*/run.json"):
        pid = json.loads(run.read_text(encoding="utf-8"))["pid"]
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(pid)], capture_output=True)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--luzd", type=Path, required=True)
    parser.add_argument("--image", default=None)
    parser.add_argument("--keep", action="store_true")
    args = parser.parse_args()
    root = Path(tempfile.mkdtemp(prefix="luzd-spike-"))
    result: dict = {"data": str(root)}
    service = start_luzd(args.luzd, root)
    try:
        cli = Session("luzd-spike/0.1")
        images = cli.call("images.list")["images"]
        image = args.image or next(i["id"] for i in images if i["id"].endswith("luz17") or i["variant"] != "none")
        result["image"] = image
        config = {"luz_config": "1.1", "profile": "testing", "image": {"id": image}, "display": {"keep_on": True}}
        device = cli.call("devices.create", {"name": "Spike phone", "config": config})
        result["created"] = {k: device[k] for k in ("id", "adb_port", "creator", "state")}
        started = time.time()
        cli.call("devices.start", {"device": "Spike phone"})
        running = cli.wait_state("running", 240)
        result["boot"] = {"boot_ms": running.get("boot_ms"), "wall_s": round(time.time() - started, 1),
                          "progress_events": cli.progress}
        result["status"] = cli.call("device.call", {"device": "Spike phone", "method": "vm.status"}).get(
            "boot_completed")
        result["frames"] = cli.call("device.call", {"device": "Spike phone", "method": "display.frames",
                                                    "params": {"index": 0}}).get("name")
        result["control"] = control_through_service(cli, result["frames"])

        subprocess.run(["taskkill", "/F", "/PID", str(service.pid)], capture_output=True)
        service.wait(30)
        service = start_luzd(args.luzd, root)
        again = Session("luzd-spike/0.1")
        adopted = again.call("devices.get", {"device": "Spike phone"})
        result["adopted"] = {"state": adopted["state"], "started_by": adopted.get("started_by")}
        time.sleep(3)
        result["after_restart_call"] = again.call("device.call", {"device": "Spike phone", "method": "vm.status"}).get(
            "boot_completed")
        stopped = again.call("devices.stop", {"device": "Spike phone"})
        result["stopped"] = stopped["state"]
        again.call("devices.delete", {"device": "Spike phone"})
        result["left"] = len(again.call("devices.list")["devices"])
        again.call("service.shutdown", {"stop_devices": True})
        service.wait(30)
        result["service_exit"] = service.returncode
    finally:
        if service.poll() is None:
            service.kill()
        kill_devices(root)
        if not args.keep:
            shutil.rmtree(root, ignore_errors=True)
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
