# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Stability check of an image (step 6 of the image pipeline): idle, then the reference scenario, then
no ANR and no crash of a system process.

    python tests/stability/stability_check.py --image IMAGE_ID [--layer LAYER_ID]... [--idle-min 30]
        [--scenario-min 30] [--cpus N] [--memory MiB] [--adb adb] [--adb-server-port 5137] [--keep] [--report FILE]

Talks to the user's `luzd` over `lea/1` (the Python client; `luzd` is started when it does not run): creates a
throwaway device (label `purpose: stability-check`), starts it, waits until it runs, leaves it idle, then plays the
reference scenario over ADB (launcher, app list, settings scrolled, the phone's own apps, recent apps; with a Google
services layer the Play Store too) until the time is up. The verdict comes from the device's health
(LVMP 1.6 `vm.health`); Android's own event log (`am_anr`, `am_crash`) is read as a cross-check.

Fails on: any ANR, a framework restart, an init service restart loop, a crash of a system process (Android
packages, system binaries). Other apps' crashes and low memory are reported, not failed. Exit code 0 = passed.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import time
from pathlib import Path
from typing import Any, Dict, List

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "clients" / "python"))

from luzarix_emulator import ApiError, Client  # noqa: E402

CLIENT = "stability-check/0.1.0"
BOOT_TIMEOUT = 600.0
FAILING = {"anr", "system_restart", "service_restarts"}
SYSTEM_PREFIXES = ("android", "system", "com.android.", "/system/", "/vendor/", "/apex/", "/product/",
                   "/system_ext/", "com.google.android.gms", "com.google.android.gsf")
APPS = ("org.fossify.contacts", "org.fossify.phone", "org.fossify.gallery", "com.android.documentsui",
        "org.fossify.messages", "org.fossify.filemanager", "com.android.vending")


def failing(issue: Dict[str, Any]) -> bool:
    if issue["kind"] in FAILING:
        return True
    return issue["kind"] in ("crash", "native_crash") and issue["process"].startswith(SYSTEM_PREFIXES)


class Adb:
    def __init__(self, adb: str, server_port: int, port: int):
        self.base = [adb, "-P", str(server_port)]
        self.serial = f"127.0.0.1:{port}"

    def run(self, *args: str, timeout: float = 60) -> str:
        result = subprocess.run([*self.base, "-s", self.serial, *args], capture_output=True, text=True,
                                timeout=timeout)
        return result.stdout

    def connect(self) -> None:
        subprocess.run([*self.base, "connect", self.serial], capture_output=True, timeout=30)

    def shell(self, command: str, timeout: float = 60) -> str:
        return self.run("shell", command, timeout=timeout)


class Scenario:
    """The reference scenario as input through ADB; one round takes about a minute."""

    def __init__(self, adb: Adb, width: int, height: int):
        self.adb, self.w, self.h = adb, width, height
        packages = adb.shell("pm list packages")
        self.apps = [app for app in APPS if f"package:{app}\n" in packages + "\n"]

    def key(self, name: str) -> None:
        self.adb.shell(f"input keyevent {name}")

    def swipe(self, up: bool, duration_ms: int = 250) -> None:
        x = self.w // 2
        top, bottom = self.h // 4, self.h * 3 // 4
        start, end = (bottom, top) if up else (top, bottom)
        self.adb.shell(f"input swipe {x} {start} {x} {end} {duration_ms}")

    def open(self, command: str, scrolls: int) -> None:
        self.adb.shell(command)
        time.sleep(2.5)
        for _ in range(scrolls):
            self.swipe(True)
            time.sleep(0.6)
        for _ in range(scrolls):
            self.swipe(False)
            time.sleep(0.6)
        self.key("KEYCODE_BACK")
        time.sleep(1)

    def round(self) -> None:
        self.key("KEYCODE_HOME")
        time.sleep(1.5)
        self.swipe(True, 300)                    # the app list
        time.sleep(1.5)
        self.swipe(False, 300)
        time.sleep(1)
        self.open("am start -W -a android.settings.SETTINGS", 4)
        for app in self.apps:
            self.open(f"monkey -p {app} -c android.intent.category.LAUNCHER 1", 2)
        self.key("KEYCODE_APP_SWITCH")
        time.sleep(2)
        self.key("KEYCODE_HOME")
        time.sleep(1)


def runtime_log(client: Client, device: str, lines: int = 20) -> str:
    """The end of the device's runtime log, kept in the report before the device goes."""
    folder = Path(client.call("service.info")["data_dir"]) / "devices" / device
    tails = []
    for name in ("runtime.jsonl", "serial.log"):
        try:
            text = (folder / name).read_text(encoding="utf-8", errors="replace").splitlines()
        except OSError:
            continue
        tails.append(f"--- {name}\n" + "\n".join(text[-lines:]))
    return "\n".join(tails)


def wait_running(client: Client, device: str) -> Dict[str, Any]:
    deadline = time.time() + BOOT_TIMEOUT
    while time.time() < deadline:
        info = client.call("devices.get", {"device": device})
        if info["state"] == "running":
            return info
        if info["state"] == "stopped":
            raise SystemExit(f"the device stopped while booting: {info.get('error')}\n{runtime_log(client, device)}")
        time.sleep(2)
    raise SystemExit(f"the device did not boot in time\n{runtime_log(client, device)}")


def logcat_counts(adb: Adb) -> Dict[str, int]:
    events = adb.shell("logcat -b events -d", timeout=120)
    return {tag: sum(1 for line in events.splitlines() if f" {tag}" in line) for tag in ("am_anr", "am_crash")}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--image", required=True)
    parser.add_argument("--layer", action="append", default=[])
    parser.add_argument("--idle-min", type=float, default=30)
    parser.add_argument("--scenario-min", type=float, default=30)
    parser.add_argument("--cpus", type=int)
    parser.add_argument("--memory", type=int)
    parser.add_argument("--adb", default="adb")
    parser.add_argument("--adb-server-port", type=int, default=5137)
    parser.add_argument("--keep", action="store_true", help="keep the device afterwards")
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()

    config: Dict[str, Any] = {"luz_config": "1.2", "profile": "testing", "image": {"id": args.image},
                              "display": {"keep_on": True}}
    if args.layer:
        config["layers"] = args.layer
    if args.cpus:
        config["cpu"] = {"count": args.cpus}
    if args.memory:
        config["memory"] = {"size_mib": args.memory}
    client = Client.connect(CLIENT, events=["device.health"])
    name = f"stability {args.image[-12:]} {time.strftime('%H%M%S')}"
    device = client.call("devices.create", {"name": name, "labels": {"purpose": "stability-check"},
                                            "config": config})
    report: Dict[str, Any] = {"image": args.image, "layers": args.layer, "config": device["config"],
                              "idle_min": args.idle_min, "scenario_min": args.scenario_min}
    try:
        started = time.time()
        client.call("devices.start", {"device": device["id"]})
        info = wait_running(client, device["id"])
        report["boot_ms"] = info.get("boot_ms")
        report["boot_wall_s"] = round(time.time() - started, 1)
        adb = Adb(args.adb, args.adb_server_port, info["adb_port"])
        adb.connect()
        print(f"[{time.strftime('%H:%M:%S')}] running after {report['boot_wall_s']} s; idle {args.idle_min} min",
              flush=True)
        time.sleep(args.idle_min * 60)
        size = adb.shell("wm size").strip().rsplit(" ", 1)[-1]
        width, height = (int(v) for v in size.split("x")) if "x" in size else (720, 1280)
        scenario = Scenario(adb, width, height)
        print(f"[{time.strftime('%H:%M:%S')}] scenario {args.scenario_min} min, apps {scenario.apps}", flush=True)
        rounds, until = 0, time.time() + args.scenario_min * 60
        while time.time() < until:
            scenario.round()
            rounds += 1
        report["scenario_rounds"] = rounds
        health = client.call("device.call", {"device": device["id"], "method": "vm.health"})
        report["health"] = health
        report["logcat"] = logcat_counts(adb)
    finally:
        if not args.keep:
            try:
                client.call("devices.delete", {"device": device["id"]})
            except ApiError as error:
                print(f"could not delete the device: {error}", file=sys.stderr)
        client.close()

    issues: List[Dict[str, Any]] = report["health"]["issues"]
    report["failed_by"] = [issue for issue in issues if failing(issue)]
    report["passed"] = not report["failed_by"] and report["logcat"]["am_anr"] == 0
    text = json.dumps(report, indent=2, ensure_ascii=False)
    if args.report:
        args.report.write_text(text + "\n", encoding="utf-8")
    print(text)
    print("PASSED" if report["passed"] else "FAILED")
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
