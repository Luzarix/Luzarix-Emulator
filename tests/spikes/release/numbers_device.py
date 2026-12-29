# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The service and the devices of one measurement of `release_numbers.py`.

The data folder stays between the measurements, for the image's prepared disk; the devices of an earlier, cut off one are
deleted at the start. Devices are silent on this computer, and take ADB ports from `--first-port` up.
"""

from __future__ import annotations

import contextlib
import json
import shutil
import socket
import subprocess
import threading
import time
from pathlib import Path

import psutil

import block_check
from block_check import ADB, HIDDEN, ApiError, Client, Device
from numbers_costs import on_disk_mib
from numbers_records import read_json, write_json
from numbers_troubles import LogPlace, together, troubles

EVENTS = block_check.EVENTS + ("stream.state",)
LOWEST_PORT = 7100          # the service's own first ADB port
PROCESSES = "processes.json"


def remember(work: Path, process: psutil.Process) -> None:
    """Notes a process of ours, so that a later run can end it by its id."""
    known = (read_json(work / PROCESSES) or {}).get("processes", [])
    write_json(work / PROCESSES, {"processes": [*known, {"pid": process.pid, "created": process.create_time()}]})


def ours(work: Path) -> list[psutil.Process]:
    """The noted processes that still run, with everything they started. An id used again is another process."""
    found: dict[int, psutil.Process] = {}
    for entry in (read_json(work / PROCESSES) or {}).get("processes", []):
        with contextlib.suppress(psutil.Error):
            process = psutil.Process(entry["pid"])
            if abs(process.create_time() - entry["created"]) < 0.01:
                found.update({member.pid: member for member in (process, *process.children(recursive=True))})
    return list(found.values())


def end_ours(work: Path) -> int:
    """Ends what an earlier measurement left running."""
    left = ours(work)
    for process in left:
        with contextlib.suppress(psutil.Error):
            process.kill()
    psutil.wait_procs(left, timeout=30)
    (work / PROCESSES).unlink(missing_ok=True)
    return len(left)


class Bench:
    def __init__(self, options, note):
        self.options, self.work, self.note = options, options.work, note
        self.mode, self.waits = options.graphics, options.waits
        self.booted: dict[str, float] = {}      # when each device of this measurement was up
        self.most_mib = 0                       # the largest the data folder was seen
        self.ended = threading.Event()
        threading.Thread(target=self.watch_disk, name="disk", daemon=True).start()
        self.logs: dict[str, LogPlace] = {}     # of the devices that run
        self.resumed: set[str] = set()          # those of them that went on from a saved Android
        self.android: list[dict] = []           # what went wrong inside Android, one entry for each boot
        try:
            self.start()
        except (ApiError, OSError):         # a data folder the power went away over: nothing in it is worth keeping
            end_ours(self.work)
            shutil.rmtree(self.work / "data", ignore_errors=True)
            self.start()
        for info in self.call("devices.list")["devices"]:
            self.delete(info)

    def start(self) -> None:
        """`LUZD_*` are in the environment already: every process of this run has them."""
        self.process = subprocess.Popen([str(self.options.programs / "luzd.exe"), "--quiet-ms", "7200000"],
                                        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                        creationflags=HIDDEN)
        remember(self.work, psutil.Process(self.process.pid))
        self.client = Client.connect("release-numbers/1", EVENTS, start=False, timeout=60)

    def call(self, method: str, limit: float = 600, **params):
        return self.client.call(method, params or None, timeout=limit)

    def folder(self, info: dict) -> Path:
        return self.work / "data" / "devices" / info["id"]

    @contextlib.contextmanager
    def own_ports(self):
        """The service takes the first free port. ADB servers of other programs remember the lower ones and would take a
        device's only connection, so those are occupied until the device is made: its port is chosen after its disk was
        copied, which takes minutes on a busy computer. A port somebody else has now is taken as soon as it is free."""
        held, ending = {}, threading.Event()

        def hold() -> None:
            while True:
                for port in range(LOWEST_PORT, self.options.first_port):
                    if port not in held:
                        taken = socket.socket()
                        try:
                            taken.bind(("127.0.0.1", port))
                            taken.listen(1)
                            held[port] = taken
                        except OSError:
                            taken.close()
                if ending.wait(0.1):
                    return

        holder = threading.Thread(target=hold, name="ports", daemon=True)
        holder.start()
        time.sleep(0.5)
        try:
            yield
        finally:
            ending.set()
            holder.join(30)
            for taken in held.values():
                taken.close()

    def prepare(self) -> bool:
        """The image's prepared disk, made once for all measurements of this run. True when it was made now."""
        image = next(i for i in self.call("images.list")["images"] if i["id"] == self.options.image)
        if image.get("prepared"):
            return False
        with self.own_ports():
            began = time.time()
            self.call("images.prepare", 1800, image=self.options.image)
        self.note("prepare_s", round(time.time() - began, 1))
        return True

    def create(self, prepared: bool = True, profile: str | None = None, mode: str | None = None, **members) -> dict:
        """A silent device that starts from the prepared disk, or a plain one. It keeps its share of the processor when nobody
        looks at it: only the part `idle` is about the usual `power_mode`."""
        if prepared:
            self.prepare()
        config = {"luz_config": "1.4", "profile": profile or self.options.profile, "power_mode": "performance",
                  "image": {"id": self.options.image}, "gpu": {"mode": mode or self.mode}, "display": {"keep_on": True},
                  "network": {"mode": "wifi"}, **members}
        name = f"Numbers {time.time_ns() // 1_000_000 % 100_000_000}"
        for last in (False, True):
            with self.own_ports():
                info = self.call("devices.create", 1200, name=name, config=config, prepared=prepared)
            if info["adb_port"] >= self.options.first_port:
                break
            if last:
                raise RuntimeError(f"the device has the ADB port {info['adb_port']}, below {self.options.first_port}")
            self.delete(info)
        (self.folder(info) / "sound.json").write_text(json.dumps({"percent": 0, "muted": True}), encoding="utf-8")
        return info

    def boot(self, info: dict) -> dict:
        """Starts the device and waits for Android: `boot_ms` counts from the start of the virtual machine, `wall_s` from the
        call."""
        self.look_at_android(info)
        self.logs[info["id"]] = LogPlace(self.folder(info))
        try:
            wall = block_check.boot(self.client, info, self.options.boot_limit)
        except (RuntimeError, TimeoutError):
            if info.get("prepared"):        # it may be the disk all devices of this run are made from
                with contextlib.suppress(ApiError):
                    self.call("images.prepared_delete", image=self.options.image)
            raise
        self.booted[info["id"]] = time.time()
        now = self.call("devices.get", device=info["id"])
        if (now.get("restored") or {}).get("resumed"):
            self.resumed.add(info["id"])
        stages = (read_json(self.folder(info) / "boot.json") or {}).get("stages_ms", {})
        return {"boot_ms": now.get("boot_ms"), "wall_s": wall, "stages_ms": stages, "restored": now.get("restored")}

    def running(self, **members) -> tuple[Device, dict]:
        """A device made and booted, with ADB."""
        info = self.create(**members)
        self.note("boot", self.boot(info) | {"prepared": bool(info.get("prepared"))})
        return self.attach(info), info

    def device(self, info: dict) -> Device:
        return Device(self.client, info, self.work)

    def attach(self, info: dict) -> Device:
        device = self.device(info)
        device.connect_adb()
        return device

    def picture(self, info: dict, path: Path) -> None:
        """The newest frame of the device as a file, read on the host: ADB may not be there yet."""
        path.unlink(missing_ok=True)
        done = subprocess.run([str(self.options.programs / "luzctl.exe"), "device", info["id"], "screenshot", str(path)],
                              capture_output=True, timeout=60, creationflags=HIDDEN)
        if done.returncode or not path.is_file():
            raise RuntimeError(f"no picture: {(done.stdout + done.stderr).decode('utf-8', 'replace').strip()[-300:]}")

    def detach(self, device: Device) -> None:
        """ADB is a use of the device; an idle one has none."""
        subprocess.run([*ADB, "disconnect", device.serial], capture_output=True, timeout=60, creationflags=HIDDEN)

    def processes(self, info: dict) -> list[psutil.Process]:
        """The runtime of the device and every process it started."""
        with contextlib.suppress(psutil.Error, KeyError, TypeError):
            runtime = psutil.Process((read_json(self.folder(info) / "run.json") or {})["pid"])
            if runtime.name() == "luzvm.exe":
                return [runtime, *runtime.children(recursive=True)]
        return []

    def stop(self, info: dict) -> float:
        """Seconds until the device is off and its processes are gone."""
        began, members = time.time(), self.processes(info)
        self.look_at_disk()
        self.call("devices.stop", device=info["id"], timeout_ms=60000)
        while self.call("devices.get", device=info["id"])["state"] != "stopped" and time.time() - began < 120:
            time.sleep(0.2)
        psutil.wait_procs(members, timeout=60)
        took = round(time.time() - began, 1)
        self.look_at_android(info)
        return took

    def look_at_android(self, info: dict) -> None:
        """Notes the troubles of the boot that is over. An Android that went on from a saved one is the same boot."""
        place = self.logs.pop(info["id"], None)
        if place:
            now, resumed = self.call("devices.get", device=info["id"]), info["id"] in self.resumed
            self.resumed.discard(info["id"])
            found = troubles(place.text(), [] if resumed else now.get("health") or [])
            if resumed and self.android:
                found = together(self.android.pop()["troubles"], found)
            self.android.append({"mode": now["config"]["gpu"]["mode"], "troubles": found})

    def look_at_disk(self) -> None:
        with contextlib.suppress(OSError):      # a folder that is being deleted
            self.most_mib = max(self.most_mib, on_disk_mib(self.work / "data")["all"])

    def watch_disk(self) -> None:
        """A few files every 15 s: the most is needed while a disk is made, not when a device stops."""
        while not self.ended.wait(15):
            self.look_at_disk()

    def delete(self, info: dict) -> None:
        members = self.processes(info)
        self.look_at_disk()
        if self.call("devices.get", device=info["id"])["state"] != "stopped":
            self.call("devices.kill", device=info["id"])
        psutil.wait_procs(members, timeout=60)
        self.look_at_android(info)
        self.call("devices.delete", device=info["id"], force=True)

    def end(self) -> None:
        """Deletes the devices and ends the service; the prepared disk stays."""
        try:
            for info in self.call("devices.list")["devices"]:
                self.delete(info)
            self.call("service.shutdown", stop_devices=True)
            self.process.wait(30)
        except (ApiError, subprocess.TimeoutExpired, OSError) as error:
            self.note("end", f"{type(error).__name__}: {error}")
        self.ended.set()
        self.note("data_folder_most_mib", self.most_mib)
        self.note("android_boots", self.android)
        end_ours(self.work)
