# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""One device of a release pair (image + runtime pack) through the service: the features of LVMP 1.12 end to end.

    python tests/spikes/release/block_check.py --programs FOLDER --pack FOLDER --images FOLDER --image ID
        [--graphics gpu] [--profile testing] [--network mobile] [--may-sleep] [--only camera,sound] [--keep] [--hold MINUTES]
    python tests/spikes/release/block_check.py --attach WORK/block-check-gpu --only camera

Starts its own `luzd` with its own data folder and endpoint; the user's service and devices are left alone. Creates a
device with `luzvm`, waits for Android, runs the checks one after another and compares what the API says with what
Android says over ADB (own ADB server, port 5137). Writes `report.json` and the screenshots into the data folder's
parent and prints the report; exit code 1 when a check failed. No window opens.

`--hold` leaves the device running after the checks, for `--attach` from another shell, until its minutes are over or a
file `stop` appears in the folder.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
import traceback
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "clients" / "python"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from luzarix_emulator import ApiError, Client  # noqa: E402

import device_checks  # noqa: E402
import game_checks  # noqa: E402
import look_checks  # noqa: E402
import person_checks  # noqa: E402
import proxy_checks  # noqa: E402
import saving_checks  # noqa: E402
import signal_checks  # noqa: E402

ADB = ["adb", "-P", "5137"]
HIDDEN = 0x08000000                                  # CREATE_NO_WINDOW
NAME = "Block check"
EVENTS = ("device.state", "device.boot_progress", "device.event")
LEAST_FREE_GIB = 8
NETWORKS = {"wifi": {"mode": "wifi"}, "mobile": {"mode": "mobile", "country": "RU"},
            "none": {"mode": "none"}}


class Device:
    """The device under test: calls through the service, Android's own view through ADB."""

    def __init__(self, client: Client, info: dict, folder: Path):
        self.client, self.id, self.folder, self.serial = client, info["id"], folder, ""

    def call(self, method: str, params: dict | None = None):
        return self.client.call("device.call", {"device": self.id, "method": method, "params": params or {}})

    def refused(self, method: str, params: dict | None = None) -> str:
        """The kind of the refusal; empty when the call went through."""
        try:
            self.call(method, params)
        except ApiError as error:
            return error.kind
        return ""

    def adb(self, *words: str, timeout: float = 60) -> str:
        done = subprocess.run([*ADB, "-s", self.serial, *words], capture_output=True, timeout=timeout,
                              creationflags=HIDDEN)
        return done.stdout.decode("utf-8", "replace").strip()

    def shell(self, line: str, timeout: float = 60) -> str:
        return self.adb("shell", line, timeout=timeout)

    def connect_adb(self) -> str:
        self.serial = f"127.0.0.1:{self.call('vm.status')['adb_port']}"
        ends = time.time() + 180
        # An earlier device on this port is still listed as offline, and `connect` leaves such an entry as it is.
        subprocess.run([*ADB, "disconnect", self.serial], capture_output=True, timeout=60, creationflags=HIDDEN)
        while time.time() < ends:
            subprocess.run([*ADB, "connect", self.serial], capture_output=True, timeout=60, creationflags=HIDDEN)
            if self.adb("get-state") == "device":
                return self.shell("getprop ro.build.version.release")
            time.sleep(3)
        raise TimeoutError("no ADB")

    def find_text(self, text: str, limit: float) -> list[int] | None:
        """Left, top, right and bottom of the first element with this text, as soon as it is on the screen."""
        ends = time.time() + limit
        while True:
            tree = self.call("agent.ui.tree").get("xml", "")
            found = re.search(rf'<node[^>]*text="{re.escape(text)}"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', tree)
            if found or time.time() >= ends:
                return [int(side) for side in found.groups()] if found else None
            time.sleep(0.5)

    def tap_text(self, text: str, limit: float) -> bool:
        """Touches the element near its top (the system bars may cover its lower part)."""
        bounds = self.find_text(text, limit)
        if bounds:
            point = {"pointer": 0, "x": (bounds[0] + bounds[2]) // 2, "y": bounds[1] + 12}
            self.call("input.touch", {"events": [{"action": "down", **point}, {"action": "up", **point}]})
        return bounds is not None

    def log(self) -> str:
        """What the runtime wrote about this device."""
        return next(self.folder.glob(f"data/devices/{self.id}/runtime.jsonl")).read_text(encoding="utf-8")

    def screenshot(self, name: str) -> str:
        path = self.folder / f"{name}.png"
        data = subprocess.run([*ADB, "-s", self.serial, "exec-out", "screencap", "-p"], capture_output=True,
                              timeout=60, creationflags=HIDDEN).stdout
        path.write_bytes(data)
        return path.name


def start_service(options: argparse.Namespace, root: Path) -> subprocess.Popen:
    (root / "config").mkdir(parents=True)
    settings = {"runtime_exe": str(options.programs / "luzvm.exe"), "crosvm": str(options.pack / "crosvm.exe"),
                "images_dir": str(options.images)}
    (root / "config" / "settings.json").write_text(json.dumps(settings), encoding="utf-8")
    os.environ.update(LUZD_DATA_DIR=str(root / "data"), LUZD_CONFIG_DIR=str(root / "config"),
                      LUZ_LOW_MEMORY_MIB="1000000", LUZD_ENDPOINT=rf"\\.\pipe\luzarix-emulator-check-{os.getpid()}")
    return subprocess.Popen([str(options.programs / "luzd.exe"), "--quiet-ms", "1800000"], stdin=subprocess.DEVNULL,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=HIDDEN)


def boot(client: Client, info: dict, limit: float) -> float:
    began = time.time()
    client.call("devices.start", {"device": info["id"]}, timeout=limit)
    while time.time() - began < limit:
        found = client.call("devices.get", {"device": info["id"]})
        if found["state"] == "running":
            return round(time.time() - began, 1)
        if found["state"] == "stopped":
            raise RuntimeError(f"the device ended: {found.get('error') or found}")
        time.sleep(1)
    raise TimeoutError(f"no boot in {limit:.0f} s")


def run_checks(device: Device, only: list[str], report: dict, save) -> None:
    usual = {**device_checks.CHECKS, **signal_checks.CHECKS, **proxy_checks.CHECKS, **saving_checks.CHECKS,
             **look_checks.CHECKS}
    known = {**usual, **signal_checks.LONG_CHECKS, **person_checks.LONG_CHECKS, **game_checks.LONG_CHECKS}
    for name, check in known.items():
        if name not in (only or usual):
            continue
        began = time.time()
        try:
            found = check(device)
            found["ok"] = all(found["expect"].values())
        except Exception as error:  # the next check still says something
            found = {"ok": False, "error": f"{type(error).__name__}: {error}", "at": traceback.format_exc()[-400:]}
        found["seconds"] = round(time.time() - began, 1)
        report["checks"][name] = found
        save()


def screen_stalls(device: Device) -> list[str]:
    """When Android says that the screen stood still: a check that only waits longer would hide it."""
    said = device.shell("logcat -d -s SurfaceFlinger:W BLASTSyncEngine:E | grep -E 'driver stall|commit callback'")
    return said.splitlines()


def keep_logs(root: Path) -> None:
    """What the device wrote, before it is deleted: without it nobody can tell why it failed."""
    for file in (root / "data/devices").glob("*/**/*"):
        if file.suffix in (".log", ".json", ".jsonl") and file.is_file():
            kept = root / "failed" / file.relative_to(root / "data/devices")
            kept.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(file, kept)


def hold(root: Path, info: dict, serial: str, minutes: float) -> None:
    """Leaves the device to other shells."""
    held = {"endpoint": os.environ["LUZD_ENDPOINT"], "device": info, "serial": serial}
    (root / "held.json").write_text(json.dumps(held), encoding="utf-8")
    ends = time.time() + minutes * 60
    while time.time() < ends and not (root / "stop").exists():
        time.sleep(1)


def attach(root: Path, only: list[str]) -> int:
    """The checks on a device another shell holds."""
    held = json.loads((root / "held.json").read_text(encoding="utf-8"))
    os.environ["LUZD_ENDPOINT"] = held["endpoint"]
    device = Device(Client.connect("block-check/1", EVENTS, start=False, timeout=30), held["device"], root)
    device.serial = held["serial"]
    report: dict = {"checks": {}}
    run_checks(device, only, report, lambda: None)
    print(json.dumps(report, indent=1, ensure_ascii=False))
    return int(not all(check["ok"] for check in report["checks"].values()))


def read_options() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("--programs", "--pack", "--images", "--work", "--attach"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--image")
    parser.add_argument("--graphics", default="auto")
    parser.add_argument("--profile", choices=("minimal", "automation", "testing", "performance"), default="testing")
    parser.add_argument("--only", type=lambda text: [name for name in text.split(",") if name], default=[])
    parser.add_argument("--network", choices=NETWORKS, default="wifi")
    parser.add_argument("--apps", type=lambda text: [name for name in text.split(",") if name], default=[])
    parser.add_argument("--boot-limit", type=float, default=600)
    parser.add_argument("--may-sleep", action="store_true")
    parser.add_argument("--keep", action="store_true")
    parser.add_argument("--hold", type=float, default=0)
    options = parser.parse_args()
    if options.attach:
        return options
    if not all((options.programs, options.pack, options.images, options.work, options.image)):
        parser.error("--programs, --pack, --images, --image and --work are needed")
    if shutil.disk_usage(options.work.anchor).free < LEAST_FREE_GIB << 30:
        parser.error(f"less than {LEAST_FREE_GIB} GiB free")
    return options


def main() -> int:
    options = read_options()
    if options.attach:
        return attach(options.attach, options.only)
    root = options.work / f"block-check-{options.graphics}"
    shutil.rmtree(root, ignore_errors=True)
    report: dict = {"started": time.strftime("%Y-%m-%d %H:%M"), "graphics": options.graphics, "checks": {}}
    service = start_service(options, root)

    def save() -> None:
        (root / "report.json").write_text(json.dumps(report, indent=1, ensure_ascii=False), encoding="utf-8")

    client = None
    try:
        client = Client.connect("block-check/1", EVENTS, start=False, timeout=30)
        config = {"luz_config": "1.4", "profile": options.profile, "image": {"id": options.image},
                  "gpu": {"mode": options.graphics}, "display": {"keep_on": not options.may_sleep},
                  "network": NETWORKS[options.network], **({"apps": options.apps} if options.apps else {})}
        info = client.call("devices.create", {"name": NAME, "config": config})
        report["boot_s"] = boot(client, info, options.boot_limit)
        device = Device(client, info, root)
        report["android"] = device.connect_adb()
        run_checks(device, options.only, report, save)
        report["screen_stalls"] = screen_stalls(device)
        if report["screen_stalls"] or not all(check["ok"] for check in report["checks"].values()):
            keep_logs(root)
        if options.hold:
            hold(root, info, device.serial, options.hold)
        began = time.time()
        client.call("devices.stop", {"device": info["id"], "timeout_ms": 60000}, timeout=120)
        report["stop_s"] = round(time.time() - began, 1)
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
        keep_logs(root)
    finally:
        save()
        if client:
            for method, params in [("devices.kill", {"device": NAME}), ("devices.delete", {"device": NAME}),
                                   ("service.shutdown", {"stop_devices": True})]:
                if options.keep and method == "devices.delete":
                    continue
                try:
                    client.call(method, params)
                except ApiError:
                    pass
        try:
            service.wait(30)
        except subprocess.TimeoutExpired:
            service.kill()
    print(json.dumps(report, indent=1, ensure_ascii=False))
    return int("error" in report or not all(check["ok"] for check in report["checks"].values()))


if __name__ == "__main__":
    sys.exit(main())
