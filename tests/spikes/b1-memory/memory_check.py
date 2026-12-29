# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Guest memory check (stage B1): does memory that the guest frees go back to Windows, and what does a touch cost?

    python tests/spikes/b1-memory/memory_check.py --crosvm CROSVM --kernel KERNEL --init INIT --modules DIR
        [--memory 2048] [--fill 600] [--wait 40] [--cpus 2] [--off] [--no-reporting] [--out DIR]

INIT is `init.c` of this folder built static on Linux; DIR is the `lib/modules/<release>` folder of the kernel. Prints
for every step the guest's time, the errors in its pattern, and the working set of crosvm at that moment. `--off` sets
LUZ_GUEST_BLOCKS=0 (all guest memory mapped at the start), `--no-reporting` leaves the balloon device out.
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

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "a4-hyperv"))
from hyperv_check import cpio_newc  # noqa: E402

# In the order they depend on each other.
MODULES = [
    "kernel/drivers/virtio/virtio_pci_modern_dev.ko", "kernel/drivers/virtio/virtio_pci_legacy_dev.ko",
    "kernel/drivers/virtio/virtio_pci.ko", "kernel/drivers/virtio/virtio_balloon.ko",
]


class MemoryCounters(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
        (name, ctypes.c_size_t) for name in ("peak", "working_set", "a", "b", "c", "d", "pagefile", "peak_pagefile")]


psapi = ctypes.WinDLL("psapi")
psapi.GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(MemoryCounters), wintypes.DWORD]


def working_set_mib(handle: int) -> int:
    counters = MemoryCounters()
    psapi.GetProcessMemoryInfo(handle, ctypes.byref(counters), ctypes.sizeof(counters))
    return counters.working_set >> 20


def initramfs(init: Path, modules: Path) -> bytes:
    entries = [("dev", 0o040755, 0, b""), ("dev/console", 0o020600, (5 << 8) | 1, b""), ("proc", 0o040755, 0, b""),
               ("sys", 0o040755, 0, b""), ("modules", 0o040755, 0, b""), ("init", 0o100755, 0, init.read_bytes())]
    for index, name in enumerate(MODULES):
        path = modules / name
        entries.append((f"modules/{index}-{path.name}", 0o100644, 0, path.read_bytes()))
    return cpio_newc(entries)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--crosvm", type=Path, required=True)
    parser.add_argument("--kernel", type=Path, required=True)
    parser.add_argument("--init", type=Path, required=True)
    parser.add_argument("--modules", type=Path, required=True)
    parser.add_argument("--memory", type=int, default=2048)
    parser.add_argument("--fill", type=int, default=600)
    parser.add_argument("--wait", type=int, default=40)
    parser.add_argument("--cpus", type=int, default=2)
    parser.add_argument("--off", action="store_true")
    parser.add_argument("--no-reporting", action="store_true")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()

    out = args.out or Path(tempfile.mkdtemp(prefix="luz-memory-"))
    out.mkdir(parents=True, exist_ok=True)
    serial, initrd = out / "serial.log", out / "initrd.cpio"
    serial.unlink(missing_ok=True)
    initrd.write_bytes(initramfs(args.init, args.modules))
    balloon = ["--no-balloon"] if args.no_reporting else ["--balloon-page-reporting"]
    cmdline = f"console=ttyS0 8250.nr_uarts=1 panic=-1 rdinit=/init LUZFILL={args.fill} LUZWAIT={args.wait}"
    command = [str(args.crosvm), "--log-level", "info", "run", "--hypervisor", "whpx", "--disable-sandbox",
               "--cpus", str(args.cpus), "--mem", str(args.memory), *balloon,
               "--serial", f"type=file,path={serial},num=1,console=true",
               "--initrd", str(initrd), "-p", cmdline, str(args.kernel)]
    env = dict(os.environ) | ({"LUZ_GUEST_BLOCKS": "0"} if args.off else {})
    steps: dict[str, dict] = {}
    with (out / "crosvm.log").open("wb") as log:
        proc = subprocess.Popen(command, env=env, stdout=log, stderr=subprocess.STDOUT)
        handle = int(proc._handle)  # noqa: SLF001 - the process handle for GetProcessMemoryInfo
        deadline = time.monotonic() + 4 * args.wait + 120
        while proc.poll() is None and time.monotonic() < deadline:
            text = serial.read_bytes().decode("utf-8", "replace") if serial.exists() else ""
            for name, ms, free, bad in re.findall(r"^LUZ (\S+) ms=(\d+) free=(\d+) bad=(\d+)\r?$", text, re.M):
                if name not in steps:
                    steps[name] = {"ms": int(ms), "guest_free_mib": int(free), "bad": int(bad),
                                   "crosvm_mib": working_set_mib(handle)}
            time.sleep(0.1)
        if proc.poll() is None:
            proc.kill()
        proc.wait()
    text = serial.read_bytes().decode("utf-8", "replace") if serial.exists() else ""
    result = {"blocks": not args.off, "reporting": not args.no_reporting, "exit": proc.returncode,
              "done": "LUZ done" in text, "modules": re.findall(r"^LUZ module (.*?)\r?$", text, re.M), "steps": steps}
    print(json.dumps(result, indent=1))
    print(f"logs: {out}", file=sys.stderr)
    return 0 if result["done"] and not any(step["bad"] for step in steps.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
