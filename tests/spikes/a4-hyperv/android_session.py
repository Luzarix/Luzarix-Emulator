# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Hyper-V enlightenments on an Android device (WU-A4-02): boot, clock choice, idle host CPU, guest clock drift.

    python tests/spikes/a4-hyperv/android_session.py [--off] [--idle-on 300] [--idle-off 300] [--image DIR]

Boots a device on `luzvm` (crosvm and image from `host/runtime/local.json`), reports boot time, the kernel's
Hyper-V lines, clocksource and clock event device, then the host CPU time of the device's crosvm processes while the
home screen stays idle with the display on and then with the display off, and the guest clock offset against the
host at the start and the end (automatic network time off). `--off` sets LUZ_WHPX_ENLIGHTENMENTS=0 for a before /
after comparison. The result goes to `hyperv_session.json` in the device folder.
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import re
import subprocess
import sys
import time
from ctypes import wintypes
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import RUNTIME_LOG, SpikeDevice  # noqa: E402

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.OpenProcess.restype = wintypes.HANDLE
kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
kernel32.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
KERNEL_LOG = re.compile(r"hyper-?v|stimer|clocksource|tsc[: ]|unstable", re.I)


def descendants(root: int) -> list[int]:
    out = subprocess.run(["powershell", "-NoProfile", "-Command",
                          "Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name | ConvertTo-Json"],
                         capture_output=True, text=True).stdout
    table = json.loads(out)
    children: dict[int, list[dict]] = {}
    for row in table:
        children.setdefault(row["ParentProcessId"], []).append(row)
    found, queue = [], [root]
    while queue:
        for row in children.get(queue.pop(), []):
            queue.append(row["ProcessId"])
            if row["Name"].lower() == "crosvm.exe":
                found.append(row["ProcessId"])
    return found


def cpu_seconds(pids: list[int]) -> float:
    total = 0.0
    for pid in pids:
        handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
        if not handle:
            continue
        times = [wintypes.FILETIME() for _ in range(4)]
        if kernel32.GetProcessTimes(handle, *[ctypes.byref(t) for t in times]):
            for t in times[2:]:
                total += (t.dwHighDateTime << 32 | t.dwLowDateTime) / 1e7
        kernel32.CloseHandle(handle)
    return total


def clock_offset_ms(device: SpikeDevice, samples: int = 7) -> dict:
    """Guest realtime minus host realtime from the sample with the shortest round trip."""
    best = None
    for _ in range(samples):
        before = time.time()
        guest = device.shell("date +%s.%N", timeout=30)
        after = time.time()
        try:
            offset = (float(guest) - (before + after) / 2) * 1000
        except ValueError:
            continue
        rtt = (after - before) * 1000
        if best is None or rtt < best["rtt_ms"]:
            best = {"offset_ms": round(offset, 2), "rtt_ms": round(rtt, 1), "host": after}
    return best or {}


def corrections(runtime_log: Path) -> int:
    text = runtime_log.read_text(encoding="utf-8", errors="replace") if runtime_log.exists() else ""
    return text.count("guest clock corrected")


def idle_phase(device: SpikeDevice, pids: list[int], seconds: int) -> dict:
    begin_cpu, begin = cpu_seconds(pids), time.monotonic()
    time.sleep(seconds)
    cpu, wall = cpu_seconds(pids) - begin_cpu, time.monotonic() - begin
    return {"wall_s": round(wall, 1), "cpu_s": round(cpu, 2), "cpu_percent_of_one_core": round(100 * cpu / wall, 2)}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--off", action="store_true", help="LUZ_WHPX_ENLIGHTENMENTS=0")
    parser.add_argument("--settle", type=int, default=90)
    parser.add_argument("--idle-on", type=int, default=300)
    parser.add_argument("--idle-off", type=int, default=300)
    parser.add_argument("--image")
    args = parser.parse_args()
    if args.off:
        os.environ["LUZ_WHPX_ENLIGHTENMENTS"] = "0"
    else:
        os.environ.pop("LUZ_WHPX_ENLIGHTENMENTS", None)

    result: dict = {"enlightenments": not args.off}
    with SpikeDevice(args.image, name="hyperv") as device:
        result["boot_s"] = device.boot_seconds
        result["device_dir"] = str(device.dir)
        sysfs = "/sys/devices/system"
        result["clocksource"] = device.shell(f"su 0 cat {sysfs}/clocksource/clocksource0/current_clocksource")
        result["available"] = device.shell(f"su 0 cat {sysfs}/clocksource/clocksource0/available_clocksource")
        result["clockevent"] = device.shell(f"su 0 cat {sysfs}/clockevents/clockevent0/current_device")
        device.shell("settings put global auto_time 0")
        pids = descendants(device.process.pid)
        result["crosvm_processes"] = len(pids)
        time.sleep(args.settle)
        runtime_log = device.dir / RUNTIME_LOG
        corrections_before = corrections(runtime_log)
        start = clock_offset_ms(device)
        result["idle_display_on"] = idle_phase(device, pids, args.idle_on)
        device.shell("input keyevent KEYCODE_SLEEP")
        result["idle_display_off"] = idle_phase(device, pids, args.idle_off)
        device.shell("input keyevent KEYCODE_WAKEUP")
        end = clock_offset_ms(device)
        if start and end:
            hours = (end["host"] - start["host"]) / 3600
            drift = end["offset_ms"] - start["offset_ms"]
            result["clock"] = {"start": start, "end": end, "drift_ms": round(drift, 2),
                               "drift_s_per_day": round(drift / hours * 24 / 1000, 2)}
        serial = device.dir / "serial.log"
        text = serial.read_bytes().decode("utf-8", "replace") if serial.exists() else ""
        result["kernel"] = [line.rstrip("\r") for line in text.splitlines()
                            if line.startswith("[") and KERNEL_LOG.search(line)][:40]
        # A correction by the runtime's time keeper inside the measured span spoils the drift figure.
        result["time_corrections_during"] = corrections(runtime_log) - corrections_before
        (device.dir / "hyperv_session.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
