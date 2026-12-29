# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A device on the runtime `luzvm` (LUZVM_EXE names the program) for spike checks: start, ADB, LVMP, stop.

    with SpikeDevice(image_dir, adb_port=6560) as device:
        device.adb("shell", "getprop", "ro.build.version.release")
        device.client.call("vm.status")

Uses its own ADB server port (5137) so the owner's ADB server is left alone; LUZ_CHECK_DEVICES names another
folder for the devices, LUZ_CHECK_GRAPHICS another graphics mode than `guest-cpu`, LUZ_CHECK_SPEC more members
of device.json (JSON). On stop the device's
disks are deleted (logs and screenshots stay) unless `keep_disks=True`: every device carries a full
OS disk, and C: fills up quickly otherwise.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import threading
import time
import uuid
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
from lvmp_client import LvmpClient  # noqa: E402

ADB = ["adb", "-P", "5137"]
LOCAL = json.loads((REPO / "host" / "runtime" / "local.json").read_text(encoding="utf-8"))
# The device runtime (ADR 0027).
LUZVM = os.environ.get("LUZVM_EXE") or sys.exit("LUZVM_EXE names no luzvm.exe")
RUNTIME = [LUZVM, "run"]
CLONE = [LUZVM, "clone"]
# Another runtime pack than the checkout's: LUZ_CHECK_CROSVM names its crosvm.
CROSVM = os.environ.get("LUZ_CHECK_CROSVM") or LOCAL["crosvm"]
RUNTIME_LOG = "runtime.jsonl"
# Seconds a boot may take; a host busy with builds needs more.
BOOT_TIMEOUT = float(os.environ.get("LUZ_BOOT_TIMEOUT_S", "300"))
ERRORS = "runtime.err"
# Another folder for the devices than the checkout's, and another graphics mode than the guest's own.
DEVICES = os.environ.get("LUZ_CHECK_DEVICES") or LOCAL["device_root"]
GRAPHICS = os.environ.get("LUZ_CHECK_GRAPHICS", "guest-cpu")


class SpikeDevice:
    def __init__(self, image_dir: str | None = None, adb_port: int = 6560, name: str = "spike",
                 keep_disks: bool = False, network: dict | None = None, crosvm: str | None = None,
                 graphics: str = GRAPHICS, cpus: int = 2, memory_mib: int = 2048, power_mode: str | None = None):
        self.keep_disks = keep_disks
        self.uuid = str(uuid.uuid4())
        self.dir = Path(DEVICES) / self.uuid
        self.serial = f"127.0.0.1:{adb_port}"
        self.spec = {"uuid": self.uuid, "name": name, "device_dir": str(self.dir),
                     "image_dir": image_dir or LOCAL["image_dir"], "crosvm": crosvm or CROSVM,
                     "adb_port": adb_port, "cpus": cpus, "memory_mib": memory_mib, "graphics": graphics,
                     "adb_public_key": (Path.home() / ".android" / "adbkey.pub").read_text().strip(),
                     "network": network or {}}
        # Members of device.json as the service would pass them for this pack and image (luz-runner spec.rs).
        self.spec.update(json.loads(os.environ.get("LUZ_CHECK_SPEC") or "{}"))
        if power_mode:                      # the render rate's floor (ADR 0022); absent: never capped
            self.spec["power_mode"] = power_mode
        self.process = None
        self.client = None
        self.booted = threading.Event()
        self.boot_seconds = None

    def start(self, boot_timeout: float = BOOT_TIMEOUT) -> "SpikeDevice":
        self.dir.mkdir(parents=True, exist_ok=True)
        (self.dir / "device.json").write_text(json.dumps(self.spec), encoding="utf-8")
        self.booted.clear()                 # a device started again waits for its new boot
        started = time.time()
        self.process = subprocess.Popen([*RUNTIME, str(self.dir / "device.json")],
                                        cwd=str(REPO / "host" / "runtime"),
                                        stderr=(self.dir / ERRORS).open("wb"))
        self.client = LvmpClient(rf"\\.\pipe\luzarix-vm-{self.uuid}",
                                 on_event=lambda method, params: self.booted.set()
                                 if method == "vm.boot_completed" else None)
        self.client.connect(120)
        if not self.booted.wait(boot_timeout):
            raise TimeoutError("no vm.boot_completed")
        self.boot_seconds = round(time.time() - started, 1)
        subprocess.run(ADB + ["start-server"], capture_output=True, timeout=30)
        for _ in range(20):
            subprocess.run(ADB + ["connect", self.serial], capture_output=True, timeout=30)
            if self.adb("get-state", timeout=30) == "device":
                return self
            time.sleep(2)
        raise TimeoutError("ADB did not attach")

    def adb(self, *args: str, timeout: float = 600) -> str:
        result = subprocess.run(ADB + ["-s", self.serial, *args], capture_output=True, text=True, timeout=timeout,
                                encoding="utf-8", errors="replace")
        return (result.stdout + result.stderr).strip()

    def shell(self, command: str, timeout: float = 600) -> str:
        return self.adb("shell", command, timeout=timeout)

    def stop(self) -> None:
        if self.client is not None:
            try:
                self.client.call("vm.shutdown", {"timeout_ms": 15000})
            except Exception:
                pass
        if self.process is not None:
            try:
                self.process.wait(60)
            except subprocess.TimeoutExpired:
                subprocess.run(["taskkill", "/T", "/F", "/PID", str(self.process.pid)], capture_output=True)
        # The ADB server stays: other checks use it at the same time.
        subprocess.run(ADB + ["disconnect", self.serial], capture_output=True, timeout=30)
        if not self.keep_disks:
            for disk in self.dir.glob("*.img"):
                try:
                    disk.unlink()
                except OSError:
                    pass

    def __enter__(self) -> "SpikeDevice":
        try:
            return self.start()
        except BaseException:
            self.stop()                 # a failed start leaves no VM behind
            raise

    def __exit__(self, *exc) -> None:
        self.stop()
