# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Hyper-V enlightenment check (WU-A4-02): a Linux kernel with a one-program initramfs on crosvm / WHPX.

    python tests/spikes/a4-hyperv/hyperv_check.py --crosvm CROSVM --kernel KERNEL --init INIT
        [--idle 60] [--cpus 2] [--off] [--out DIR]

INIT is `init.c` of this folder built static on Linux (`gcc -static -O2 -o init init.c`). The kernel uses the
enlightenments only with CONFIG_HYPERV and CONFIG_HYPERV_TIMER (any kernel built for Hyper-V guests has them; the
Android GKI kernel has neither). Prints the Hyper-V lines of the kernel log, the clocksource and clock event device the
kernel chose, interrupt counters over the guest's idle period and the host CPU time crosvm spent in it. `--off` sets
LUZ_WHPX_ENLIGHTENMENTS=0 (crosvm's own minimal Hyper-V leaves) for a before / after comparison.
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes
from pathlib import Path

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4

KERNEL_LOG = re.compile(r"hyper-?v|hv_|stimer|clocksource|clockevent|tsc[: ]|x2apic|apic", re.I)


def cpio_newc(entries: list[tuple[str, int, int, bytes]]) -> bytes:
    """An uncompressed newc archive of (name, mode, rdev, data) entries."""
    out = bytearray()

    def record(ino: int, name: str, mode: int, rdev: int, data: bytes) -> None:
        raw = name.encode() + b"\0"
        fields = [ino, mode, 0, 0, 1, 0, len(data), 0, 0, rdev >> 8, rdev & 0xFF, len(raw), 0]
        out.extend(b"070701" + b"".join(b"%08X" % f for f in fields))
        out.extend(raw)
        out.extend(b"\0" * (-(110 + len(raw)) % 4))
        out.extend(data)
        out.extend(b"\0" * (-len(data) % 4))

    for ino, (name, mode, rdev, data) in enumerate(entries, start=1):
        record(ino, name, mode, rdev, data)
    record(0, "TRAILER!!!", 0, 0, b"")
    return bytes(out)


def initramfs(init: Path) -> bytes:
    return cpio_newc([
        ("dev", 0o040755, 0, b""),
        ("dev/console", 0o020600, (5 << 8) | 1, b""),
        ("proc", 0o040755, 0, b""),
        ("sys", 0o040755, 0, b""),
        ("init", 0o100755, 0, init.read_bytes()),
    ])


def cpu_seconds(handle: int) -> float:
    times = [wintypes.FILETIME() for _ in range(4)]
    if not kernel32.GetProcessTimes(handle, *[ctypes.byref(t) for t in times]):
        return float("nan")
    kernel, user = times[2], times[3]
    return ((kernel.dwHighDateTime << 32 | kernel.dwLowDateTime) +
            (user.dwHighDateTime << 32 | user.dwLowDateTime)) / 1e7


def block(text: str, tag: str) -> list[str]:
    match = re.search(rf"^LUZ-BEGIN-{tag}\r?\n(.*?)^LUZ-END-{tag}", text, re.S | re.M)
    return [line.rstrip("\r") for line in match.group(1).splitlines()] if match else []


def irq_totals(lines: list[str]) -> dict[str, int]:
    totals = {}
    for line in lines:
        parts = line.split()
        if parts and parts[0].endswith(":"):
            totals[parts[0][:-1]] = sum(int(p) for p in parts[1:] if p.isdigit())
    return totals


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--crosvm", type=Path, default=os.environ.get("LUZ_CROSVM"), required="LUZ_CROSVM" not in os.environ)
    parser.add_argument("--kernel", type=Path, required=True)
    parser.add_argument("--init", type=Path, required=True)
    parser.add_argument("--idle", type=int, default=60)
    parser.add_argument("--cpus", type=int, default=2)
    parser.add_argument("--off", action="store_true", help="LUZ_WHPX_ENLIGHTENMENTS=0")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()

    out = args.out or Path(tempfile.mkdtemp(prefix="luz-hyperv-"))
    out.mkdir(parents=True, exist_ok=True)
    serial, initrd = out / "serial.log", out / "initrd.cpio"
    serial.unlink(missing_ok=True)
    initrd.write_bytes(initramfs(args.init))
    cmdline = f"console=ttyS0 earlycon=uart8250,io,0x3f8 panic=-1 rdinit=/init LUZIDLE={args.idle}"
    command = [str(args.crosvm), "--log-level", "info", "run", "--hypervisor", "whpx", "--disable-sandbox",
               "--cpus", str(args.cpus), "--mem", "1024", "--no-balloon",
               "--serial", f"type=file,path={serial},num=1,console=true,earlycon=true",
               "--initrd", str(initrd), "-p", cmdline, str(args.kernel)]
    env = dict(os.environ)
    if args.off:
        env["LUZ_WHPX_ENLIGHTENMENTS"] = "0"
    with (out / "crosvm.log").open("wb") as log:
        proc = subprocess.Popen(command, env=env, stdout=log, stderr=subprocess.STDOUT)
        handle = int(proc._handle)  # noqa: SLF001 - the process handle for GetProcessTimes
        started, idle_cpu = time.monotonic(), {}
        deadline = started + args.idle + 90
        while proc.poll() is None and time.monotonic() < deadline:
            text = serial.read_bytes().decode("utf-8", "replace") if serial.exists() else ""
            if "begin" not in idle_cpu and "LUZ-IDLE-BEGIN" in text:
                idle_cpu["begin"] = (time.monotonic(), cpu_seconds(handle))
            if "end" not in idle_cpu and "LUZ-IDLE-END" in text:
                idle_cpu["end"] = (time.monotonic(), cpu_seconds(handle))
            time.sleep(0.05)
        if proc.poll() is None:
            proc.kill()
        proc.wait()

    text = serial.read_bytes().decode("utf-8", "replace") if serial.exists() else ""
    kernel_lines = [line.rstrip("\r") for line in text.splitlines()
                    if line.startswith("[") and KERNEL_LOG.search(line)]
    start, end = irq_totals(block(text, "IRQ-START")), irq_totals(block(text, "IRQ-END"))
    result = {
        "enlightenments": not args.off,
        "clocksource": block(text, "CLOCKSOURCE"),
        "available": block(text, "AVAILABLE"),
        "clockevent": block(text, "CLOCKEVENT"),
        "timers": block(text, "TIMERS"),
        "irq_delta": {k: end[k] - start.get(k, 0) for k in end},
        "done": "LUZ-DONE" in text,
    }
    if "begin" in idle_cpu and "end" in idle_cpu:
        wall = idle_cpu["end"][0] - idle_cpu["begin"][0]
        cpu = idle_cpu["end"][1] - idle_cpu["begin"][1]
        result["idle"] = {"wall_s": round(wall, 2), "cpu_s": round(cpu, 3),
                          "cpu_percent_of_one_core": round(100 * cpu / wall, 2)}
    (out / "result.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print("\n".join(kernel_lines))
    print(json.dumps(result, indent=2))
    print(f"logs: {out}")
    return 0 if result["done"] else 1


if __name__ == "__main__":
    sys.exit(main())
