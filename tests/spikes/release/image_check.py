# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What a release image does beyond a plain device: recipes, the root switch, prepared disks.

    python tests/spikes/release/image_check.py --programs FOLDER --pack FOLDER --images FOLDER --image ID --work FOLDER
        [--only recipe,prepared]

`recipe`: the written example as a layer of a device without root (ADR 0033, 0030): its file, property, setting and
script, twice started, with an app of each kind, an app of the image taken away and a script that does not end; then root
is switched on again. `prepared`: `images.prepare`, two devices from the result side by
side, and what they have in common that tells them apart from nobody (ADR 0029). Own `luzd`, as `block_check.py`.
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import time
from pathlib import Path

import block_check
import small_apps
from block_check import ADB, HIDDEN, Client, Device

IDENTITY = {
    "android_id": "settings get secure android_id",
    "serial": "getprop ro.serialno",
    "bluetooth": "settings get secure bluetooth_address",
    "wlan_mac": "su 0 cat /sys/class/net/wlan0/address",
    "wlan_addresses": "ip -6 addr show wlan0 | grep -o 'inet6 [^ ]*'",
    "boot_id": "cat /proc/sys/kernel/random/boot_id",
}
# What Android keeps for itself: a file two copies share and a device of its own has with other content was made at the
# first start and may tell them apart from everybody else.
KEPT = ("su 0 sh -c 'cd /data; find misc misc_de misc_ce system system_de system_ce vendor property -type f "
        "-size -4096k -exec md5sum {} +' 2>/dev/null")


class Service:
    """A `luzd` of its own, and `luzctl` on it."""

    def __init__(self, options: argparse.Namespace, root: Path):
        self.options, self.root = options, root
        self.process = block_check.start_service(options, root)
        self.client = Client.connect("image-check/1", block_check.EVENTS, start=False, timeout=30)

    def luzctl(self, *words: str) -> str:
        done = subprocess.run([str(self.options.programs / "luzctl.exe"), *words], capture_output=True, timeout=120,
                              creationflags=HIDDEN)
        text = (done.stdout + done.stderr).decode("utf-8", "replace").strip()
        if done.returncode:
            raise RuntimeError(f"luzctl {' '.join(words[:3])}: {text[-600:]}")
        return text

    def create(self, name: str, **members) -> dict:
        config = {"luz_config": "1.4", "profile": "testing", "image": {"id": self.options.image}, **members}
        return self.client.call("devices.create", {"name": name, "config": config}, timeout=600)

    def run(self, info: dict) -> tuple[Device, float]:
        seconds = block_check.boot(self.client, info, 600)
        device = Device(self.client, info, self.root)
        device.connect_adb()
        return device, seconds

    def stop(self, info: dict) -> None:
        self.client.call("devices.stop", {"device": info["id"], "timeout_ms": 60000}, timeout=120)

    def end(self) -> None:
        for device in self.client.call("devices.list")["devices"]:
            if device["state"] != "stopped":
                self.client.call("devices.kill", {"device": device["id"]})
            self.client.call("devices.delete", {"device": device["id"]})
        self.client.call("service.shutdown", {"stop_devices": True})
        self.process.wait(30)


REMOVED = {"folder": "/product/app/org.fossify.contacts", "package": "org.fossify.contacts"}
APPS = {"system": False, "privileged": False, "user": True}      # whether a user can take it away


def extend(folder: Path, work: Path) -> None:
    """The example with everything else a recipe can hold."""
    apps = small_apps.build(work, list(APPS))
    (folder / "apps").mkdir(exist_ok=True)
    for name, apk in apps.items():
        shutil.copyfile(apk, folder / "apps" / f"{name}.apk")
    (folder / "scripts" / "endless.sh").write_bytes(b"echo endless begins\nsleep 1000 & sleep 1000\n")
    recipe_file = folder / "recipe.json"
    written = json.loads(recipe_file.read_text(encoding="utf-8"))
    written["apps"] = [{"file": f"apps/{name}.apk", "install": name} for name in APPS]
    written["remove"] = [REMOVED["folder"]]
    written["scripts"].append({"file": "scripts/endless.sh", "run": "first_start", "timeout_s": 5})
    recipe_file.write_text(json.dumps(written, indent=2), encoding="utf-8")


def apps_of_the_recipe(device: Device) -> dict:
    listed = device.shell("pm list packages")
    granted = device.shell(f"dumpsys package org.luzarix.check.privileged | grep -m1 '{small_apps.PERMISSION}: granted'")
    return {"present": [name for name in APPS if f"package:org.luzarix.check.{name}" in listed.splitlines()],
            "removed_is_there": f"package:{REMOVED['package']}" in listed.splitlines(), "privilege": granted.strip(),
            "endless": device.shell("ps -A -o ARGS | grep -c '[s]leep 1000'")}


def of_the_recipe(device: Device) -> dict:
    files = "/product/bin/hello /product/etc/my-image/welcome.txt /sdcard/Documents/welcome.txt"
    return {"file": device.shell(f"ls -l {files} 2>&1"), "says": device.shell("hello 2>&1"),
            "property": device.shell("getprop | grep -i my_image"),
            "setting": device.shell("settings get system screen_off_timeout"),
            "id": device.shell("id -u; su 0 id 2>&1 | head -1")}


def recipe(service: Service) -> dict:
    folder = service.root / "my-image"
    service.luzctl("image", "recipe", "init", str(folder))
    extend(folder, service.root / "apps")
    checked = service.luzctl("image", "recipe", "check", str(folder), "--image", service.options.image)
    layer = service.luzctl("image", "recipe", "build", str(folder), "--image", service.options.image)
    known = service.client.call("layers.list")["layers"]
    info = service.create("Recipe", layers=[known[0]["id"]], root=False)
    device, seconds = service.run(info)
    time.sleep(10)
    first, apps = of_the_recipe(device), apps_of_the_recipe(device)
    taken = {name: device.shell(f"pm uninstall org.luzarix.check.{name} 2>&1") for name in APPS}
    subprocess.run([*ADB, "-s", device.serial, "root"], capture_output=True, timeout=30, creationflags=HIDDEN)
    time.sleep(3)
    after_root = device.shell("id -u")
    service.stop(info)
    config = service.client.call("devices.get", {"device": info["id"]})["config"]
    service.client.call("devices.update", {"device": info["id"], "config": {**config, "root": True}})
    device, again = service.run(info)
    time.sleep(10)
    second, apps_again = of_the_recipe(device), apps_of_the_recipe(device)
    log = device.shell("su 0 dmesg | grep 'luzarix-agentd:' | tail -25").splitlines()
    service.stop(info)
    return {"check": checked.splitlines(), "build": layer.splitlines()[-3:], "boot_s": [seconds, again], "first": first,
            "second": second, "log": log, "id_after_adb_root": after_root, "apps": apps, "uninstalled": taken,
            "apps_again": apps_again,
            "expect": {"files and script": "No such" not in first["file"], "property": "hello" in first["property"],
                       "setting": first["setting"] == "600000", "apps": apps["present"] == list(APPS),
                       "only the user's app goes": {name: "Success" in said for name, said in taken.items()} == APPS,
                       "it stays away": apps_again["present"] == ["system", "privileged"],
                       "privilege": "granted=true" in apps["privilege"],
                       "removed": not apps["removed_is_there"] and not apps_again["removed_is_there"],
                       "endless script ended": apps["endless"] == "0",
                       "no root": "uid=0" not in first["id"] and after_root == "2000",
                       "root again": "uid=0" in second["id"]}}


def kept(device: Device) -> dict[str, str]:
    lines = (line.split(None, 1) for line in device.shell(KEPT).splitlines())
    return {words[1].strip(): words[0] for words in lines if len(words) == 2}


def prepared(service: Service) -> dict:
    began = time.time()
    done = service.client.call("images.prepare", {"image": service.options.image}, timeout=1200)
    took = round(time.time() - began, 1)
    copies = [service.create(name) for name in ("Copy one", "Copy two")]
    began = time.time()
    running = [service.run(info) for info in copies]
    time.sleep(5)
    seen = [{name: device.shell(line) for name, line in IDENTITY.items()} for device, _ in running]
    same = [name for name in IDENTITY if seen[0][name] not in ("", "null") and seen[0][name] == seen[1][name]]
    files = [kept(device) for device, _ in running]
    health = [device.call("vm.health")["issues"] for device, _ in running]
    repaired = running[0][0].shell("su 0 dmesg | grep -iE 'f2fs|ext4' | grep -iE 'recover|corrupt|error' | head -5")
    for info in copies:
        service.stop(info)
    config = {"luz_config": "1.4", "profile": "testing", "image": {"id": service.options.image}}
    info = service.client.call("devices.create", {"name": "Own", "config": config, "prepared": False}, timeout=600)
    device, own_boot = service.run(info)
    time.sleep(5)
    own = kept(device)
    service.stop(info)
    shared = sorted(path for path, digest in files[0].items() if files[1].get(path) == digest and own.get(path) != digest)
    return {"prepare_s": took, "prepared": done.get("prepared"), "boot_s": [seconds for _, seconds in running],
            "boot_of_its_own_s": own_boot, "seen": seen, "same": same, "health": health,
            "repaired": repaired.splitlines(), "files": len(files[0]), "shared_files": shared,
            "expect": {"nothing in common": not same, "healthy": not any(health), "disk whole": not repaired}}


CHECKS = {"recipe": recipe, "prepared": prepared}


def main() -> int:
    options = block_check.read_options()
    root = options.work / "image-check"
    shutil.rmtree(root, ignore_errors=True)
    service = Service(options, root)
    report = {}
    for name, check in CHECKS.items():
        if options.only and name not in options.only:
            continue
        try:
            report[name] = check(service)
            report[name]["ok"] = all(report[name]["expect"].values())
        except Exception as error:  # the other check still says something
            report[name] = {"ok": False, "error": f"{type(error).__name__}: {error}"}
        (root / "report.json").write_text(json.dumps({"checks": report}, indent=1, ensure_ascii=False), encoding="utf-8")
    if not options.keep:
        service.end()
    print(json.dumps(report, indent=1, ensure_ascii=False))
    return int(not all(check["ok"] for check in report.values()))


if __name__ == "__main__":
    sys.exit(main())
