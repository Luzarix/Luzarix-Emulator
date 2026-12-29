# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Spike measurement session over the guest console (crosvm + WHPX, Cuttlefish image).

Boot time, host idle CPU / memory of crosvm processes, guest top, guest clock offset and drift.
Usage: python measure_session.py <total seconds> <settle seconds> <idle seconds>
"""
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

SPIKE = dev_path("spike", "cf-16968706")
SERIAL, COMMANDS = SPIKE / "serial.log", SPIKE / "console.in"
BASH = str(Path(os.environ.get("ProgramFiles", "")) / "Git" / "bin" / "bash.exe")   # Git for Windows


def serial_text():
    return SERIAL.read_bytes().decode("utf-8", "replace") if SERIAL.exists() else ""


def guest(command, tag, timeout=30):
    """Runs `command` in the guest console; returns its output between markers."""
    begin, end = f"LUZ-BEGIN-{tag}", f"LUZ-END-{tag}"
    with COMMANDS.open("a", encoding="utf-8") as f:
        f.write(f"echo {begin}; {command}; echo {end}\n")
    deadline = time.time() + timeout
    while time.time() < deadline:
        text = serial_text()
        match = re.search(rf"^{begin}\r?$(.*?)^{end}\r?$", text, re.S | re.M)
        if match:
            return match.group(1).strip()
        time.sleep(0.3)
    return None


def host_processes():
    out = subprocess.run(["powershell", "-NoProfile", "-Command",
                          "Get-Process crosvm | Select-Object Id, @{n='Cpu';e={$_.TotalProcessorTime.TotalSeconds}},"
                          " @{n='Ws';e={$_.WorkingSet64}}, @{n='Pm';e={$_.PrivateMemorySize64}} | ConvertTo-Json"],
                         capture_output=True, text=True).stdout
    data = json.loads(out or "[]")
    return {p["Id"]: p for p in (data if isinstance(data, list) else [data])}


def clock_offset(tag):
    host_before = time.time()
    value = guest("date +%s.%N", tag)
    host_after = time.time()
    if not value:
        return None
    guest_time = float(value.splitlines()[-1])
    return guest_time - (host_before + host_after) / 2


def main(total, settle, idle):
    COMMANDS.write_text("")
    SERIAL.unlink(missing_ok=True)
    run = subprocess.Popen([BASH, str(Path(__file__).resolve().parent / "run2.sh"), str(total), "pci0000:00/0000:00:01.0"])
    start = time.time()
    boot = None
    while time.time() - start < 240:
        if "processing action (sys.boot_completed=1)" in serial_text():
            boot = time.time() - start
            break
        time.sleep(0.5)
    result = {"boot_completed_s": round(boot, 1) if boot else None}
    if boot is None:
        run.wait()
        return result
    for attempt in range(60):
        if guest("echo shell-ready", f"ready{attempt}", timeout=3) is not None:
            break
    result["console_ready_s"] = round(time.time() - start, 1)
    guest("dmesg -n 1", "quiet")
    result["whoami"] = guest("id; getprop ro.boot.serialno", "id")
    result["bluetooth_disable"] = guest("cmd bluetooth_manager disable 2>&1 | head -3", "bt")
    result["clock_offset_s_after_boot"] = clock_offset("clock1")
    clock1_at = time.time()
    time.sleep(settle)
    before = host_processes()
    time.sleep(idle)
    after = host_processes()
    cpu = sum(p["Cpu"] - before[i]["Cpu"] for i, p in after.items() if i in before)
    result["host_idle_cpu_percent_of_one_core"] = round(100 * cpu / idle, 2)
    result["host_processes"] = [{"cpu_percent": round(100 * (p["Cpu"] - before[i]["Cpu"]) / idle, 2),
                                 "working_set_mib": round(p["Ws"] / 2**20), "private_mib": round(p["Pm"] / 2**20)}
                                for i, p in after.items() if i in before]
    result["guest_top"] = guest("top -b -n 1 -m 10 -o PID,%CPU,RES,CMD", "top")
    result["guest_loadavg"] = guest("cat /proc/loadavg", "load")
    result["guest_memory"] = guest("grep -E 'MemTotal|MemFree|MemAvailable|Cached' /proc/meminfo", "mem")
    result["clock_offset_s_later"] = clock_offset("clock2")
    result["clock_interval_s"] = round(time.time() - clock1_at)
    run.wait()
    return result


if __name__ == "__main__":
    print(json.dumps(main(*map(int, sys.argv[1:4])), indent=2))
