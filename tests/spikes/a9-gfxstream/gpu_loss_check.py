# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A lost host GPU restarts the device (ADR 0021), end to end through `luzd` with a real GPU device.

    python tests/spikes/a9-gfxstream/gpu_loss_check.py --luzd PATH_TO_LUZD [--image IMAGE_ID] [--losses 1] [--keep]

A real driver reset is not provoked (it resets the desktop's GPU too): the check suspends the device's crosvm
processes, writes gfxstream's own loss line ("Encountered device lost.", what its Windows build logs before it ends the
process) at the end of its `crosvm.log` behind 8 KiB of spaces (crosvm's processes write through their own file
position: what the broker logs after the kill lands on the spaces, not on the line), kills `run-main` (the VM process gfxstream lives in, which a real loss ends) and lets the broker take
the rest down, as it does after a real loss. Then: `device.state` `stopped` with `cause: gpu_lost`, the service's `starting` with
`restart {attempt, of, after_ms}` and no `by`, `running` again, the incident in the GPU cache (`graphics.json`).
`--losses 4` goes on to the end of the window: three restarts, then the device stays stopped. Runs `luzd` in a fresh
data folder on its own endpoint, as `tests/spikes/api/luzd_session.py` (whose client it uses).
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "api"))
from luzd_session import Session, kill_devices, start_luzd  # noqa: E402

import psutil  # noqa: E402

LOSS_LINE = "[vk_decoder_global_state.cpp(12984)] Encountered device lost.\n"
NAME = "GPU loss check"


def crosvm_of(device_dir: Path) -> list:
    """The device's crosvm broker (its command line names the folder) and the processes it started (`run-main`,
    `device block`, `run-slirp`, ...)."""
    broker = next((process for process in psutil.process_iter(["name", "cmdline"])
                   if process.info["name"] == "crosvm.exe"
                   and str(device_dir) in " ".join(process.info["cmdline"] or [])), None)
    if broker is None:
        raise LookupError(f"no crosvm for {device_dir}")
    return [broker, *broker.children()]


def lose_gpu(device_dir: Path) -> None:
    processes = crosvm_of(device_dir)
    vm = next(p for p in processes if "run-main" in p.cmdline())
    for process in processes:
        process.suspend()
    time.sleep(1)
    with (device_dir / "crosvm.log").open("a", encoding="utf-8") as log:
        log.write(" " * 8192 + "\n" + LOSS_LINE)
    vm.kill()
    for process in processes:
        if process is not vm:
            process.resume()


def poll_state(probe: Session, wanted, timeout: float) -> bool:
    """Polls `devices.get` on a second connection (the event connection's reads block) until `wanted(state)`."""
    deadline = time.time() + timeout
    while time.time() < deadline:
        if wanted(probe.call("devices.get", {"device": NAME})["state"]):
            return True
        time.sleep(1)
    return False


def wait_event(cli: Session, matches, timeout: float) -> dict:
    """The next `device.state` that `matches`; only for events known to come (the reads block)."""
    deadline = time.time() + timeout
    while time.time() < deadline:
        for event in list(cli.events):
            cli.events.remove(event)
            if event["method"] == "device.state" and matches(event["params"]):
                return event["params"]
        cli.events.append(cli._line())
    raise TimeoutError("no such device.state")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--luzd", type=Path, required=True)
    parser.add_argument("--image", default=None)
    parser.add_argument("--losses", type=int, default=1)
    parser.add_argument("--keep", action="store_true")
    args = parser.parse_args()
    watchdog = threading.Timer(40 * 60, lambda: os._exit(3))    # the client's reads block: a stuck run ends here
    watchdog.daemon = True
    watchdog.start()
    root = Path(tempfile.mkdtemp(prefix="luzd-loss-"))
    result: dict = {"data": str(root), "rounds": []}
    service = start_luzd(args.luzd, root)
    try:
        cli = Session("gpu-loss-check/0.1", versions=["1.5"])
        images = cli.call("images.list")["images"]
        image = args.image or images[-1]["id"]
        config = {"luz_config": "1.3", "profile": "testing", "image": {"id": image}, "display": {"keep_on": True},
                  "gpu": {"mode": "auto"}}
        device = cli.call("devices.create", {"name": NAME, "config": config})
        device_dir = root / "data" / "devices" / device["id"]
        cli.call("devices.start", {"device": NAME})
        cli.wait_state("running", 300)
        probe = Session("gpu-loss-probe/0.1", versions=["1.5"])
        graphics = cli.call("devices.get", {"device": NAME}).get("graphics", {})
        result["image"], result["graphics"] = image, graphics.get("mode")
        for loss in range(1, args.losses + 1):
            started = time.time()
            lose_gpu(device_dir)
            stopped = wait_event(cli, lambda p: p["state"] == "stopped", 60)
            row = {"loss": loss, "cause": stopped.get("cause"), "error": (stopped.get("error") or "")[:120]}
            if poll_state(probe, lambda state: state != "stopped", 90):
                starting = wait_event(cli, lambda p: p["state"] == "starting", 30)
                row["restart"], row["by"] = starting.get("restart"), starting.get("by")
                poll_state(probe, lambda state: state == "running", 300)
                row["back_running_s"] = round(time.time() - started, 1)
                row["graphics"] = probe.call("devices.get", {"device": NAME}).get("graphics", {}).get("mode")
            else:
                row["restart"] = None
            result["rounds"].append(row)
            if row["restart"] is None:
                break
        cache = root / "data" / "cache" / "graphics.json"
        entries = json.loads(cache.read_text(encoding="utf-8")) if cache.exists() else {}
        result["incidents"] = {key: len(value.get("at_ms", [])) for key, value in entries.items()
                               if key.startswith("losses:")}
        if probe.call("devices.get", {"device": NAME})["state"] != "stopped":
            probe.call("devices.stop", {"device": NAME, "force": True})
        probe.call("devices.delete", {"device": NAME, "force": True})
        probe.call("service.shutdown", {"stop_devices": True})
        service.wait(30)
    finally:
        print(json.dumps(result, indent=2), flush=True)
        if service.poll() is None:
            service.kill()
        kill_devices(root)
        if not args.keep:
            shutil.rmtree(root, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
