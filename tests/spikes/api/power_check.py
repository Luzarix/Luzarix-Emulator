# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The share of the host's processor follows who uses the device (ADR 0030), on a live device; no times are judged.

    python tests/spikes/api/power_check.py IMAGE_DIR

Boots a device whose lowest power mode is `eco` and reads `vm.status` `power.processor` and the priority classes of its
processes: usual right after the boot; `economy` when idle two minutes later; a pinned `balanced` / `performance` gives
`reduced` / `usual`; an `adb push` has the usual share and a `logcat` left running does not; a clean stop from
`economy`. The runtime itself stays above normal. JSON report, exit 1 when a step differs.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import psutil

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import ADB, SpikeDevice  # noqa: E402

CLASSES = {psutil.IDLE_PRIORITY_CLASS: "idle", psutil.BELOW_NORMAL_PRIORITY_CLASS: "below",
           psutil.NORMAL_PRIORITY_CLASS: "normal", psutil.ABOVE_NORMAL_PRIORITY_CLASS: "above",
           psutil.HIGH_PRIORITY_CLASS: "high"}


def priorities(device: SpikeDevice) -> dict:
    """The priority classes per program of the runtime and its children."""
    runtime = psutil.Process(device.process.pid)
    found: dict = {}
    for process in [runtime, *runtime.children(recursive=True)]:
        try:
            found.setdefault(process.name().lower(), set()).add(CLASSES.get(process.nice(), "other"))
        except psutil.NoSuchProcess:
            pass
    return {name: sorted(classes) for name, classes in found.items()}


def share(device: SpikeDevice) -> str:
    return device.client.call("vm.status")["power"]["processor"]


def settle(device: SpikeDevice, wanted: str, timeout: float = 90) -> str:
    """The share once it is `wanted`, else the one after `timeout`."""
    end = time.time() + timeout
    while (found := share(device)) != wanted and time.time() < end:
        time.sleep(2)
    return found


def during_push(device: SpikeDevice) -> list:
    """The shares read while 300 MB go to the device."""
    with tempfile.NamedTemporaryFile(delete=False, suffix=".bin") as data:
        data.write(bytes(300 * 1024 * 1024))
    seen: list = []
    push = threading.Thread(target=device.adb, args=("push", data.name, "/data/local/tmp/power.bin"))
    push.start()
    time.sleep(1)
    while push.is_alive():
        seen.append(share(device))
        time.sleep(0.5)
    Path(data.name).unlink()
    return seen


def main(image_dir: str) -> dict:
    report: dict = {}
    wrong: list = []

    def expect(step: str, found, wanted) -> None:
        report[step] = found
        if found != wanted:
            wrong.append(f"{step}: {found!r}, not {wanted!r}")

    device = SpikeDevice(image_dir, adb_port=6640, name="w1-power", power_mode="eco")
    try:
        device.start()
        booted = time.time()
        time.sleep(40)
        expect("first_minute", share(device), "usual")
        time.sleep(max(0, 125 - (time.time() - booted)))
        expect("idle_eco", settle(device, "economy"), "economy")
        report["priorities_economy"] = priorities(device)
        expect("runtime_priority", report["priorities_economy"].get("luzvm.exe"), ["above"])
        expect("crosvm_priority", report["priorities_economy"].get("crosvm.exe"), ["below"])
        device.client.call("vm.power_mode.set", {"mode": "balanced"})
        expect("pinned_balanced", settle(device, "reduced"), "reduced")
        device.client.call("vm.power_mode.set", {"mode": "performance"})
        expect("pinned_performance", settle(device, "usual"), "usual")
        report["priorities_usual"] = priorities(device)
        device.client.call("vm.power_mode.set", {"mode": None})
        expect("unpinned", settle(device, "economy"), "economy")
        seen = during_push(device)
        report["push_shares"] = {name: seen.count(name) for name in set(seen)}
        expect("push_ends_usual", bool(seen) and seen[-1] == "usual", True)
        logcat = subprocess.Popen([*ADB, "-s", device.serial, "logcat"], stdout=subprocess.DEVNULL,
                                  stderr=subprocess.DEVNULL)
        time.sleep(45)
        expect("logcat_left_running", settle(device, "economy", 60), "economy")
        logcat.kill()
        started = time.time()
        device.client.call("vm.shutdown", {"timeout_ms": 30000})
        device.process.wait(90)
        report["stop_s_busy_host"] = round(time.time() - started, 1)
        expect("stop_exit", device.process.returncode, 0)
        report["share_log"] = [json.loads(line)["msg"] for line in (device.dir / "runtime.jsonl").read_text(
            encoding="utf-8").splitlines() if "processor share" in line]
    except Exception as error:
        wrong.append(f"{type(error).__name__}: {error}")
    finally:
        device.stop()
    report["failed"] = wrong
    return report


if __name__ == "__main__":
    outcome = main(sys.argv[1])
    print(json.dumps(outcome, indent=2))
    sys.exit(1 if outcome["failed"] else 0)
