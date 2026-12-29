# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Checks of `block_check.py` for the image's own look, its closed ADB (ADR 0051) and its first boot (ADR 0039)."""

from __future__ import annotations

import json
import re
import socket
import struct
import time
import xml.etree.ElementTree as ElementTree
from pathlib import Path

from device_checks import until

SET = Path(__file__).resolve().parents[3] / "rom" / "packages" / "luzarix-look" / "apps.json"
ROLES = {"SMS": "org.fossify.messages", "DIALER": "org.fossify.phone", "BROWSER": "org.chromium.chrome",
         "SYSTEM_GALLERY": "org.fossify.gallery"}
AN_APP = 10199                          # the number of an ordinary app, which has no rights
ADB_IN_THE_DEVICE = ":15B3 "            # port 5555 in /proc/net/tcp
# When both processes began, in ticks since the start of the kernel.
BEGAN = "for name in adbd system_server; do cut -d ' ' -f 22 /proc/$(pidof $name)/stat; done"

WATCHLIST = "WatchlistLoggingHandler: Start|NetworkWatchlistService: |SettingsShellCmd.*network_watchlist"


def greeted_as_a_stranger(port: int) -> str:
    """What Android's ADB says to a client that shows no key: `AUTH` asks for one, `CNXN` lets it in."""
    payload = b"host::\0"
    command, = struct.unpack("<I", b"CNXN")
    header = struct.pack("<6I", command, 0x01000001, 256 * 1024, len(payload), sum(payload), command ^ 0xFFFFFFFF)
    with socket.create_connection(("127.0.0.1", port), timeout=10) as link:
        link.sendall(header + payload)
        return link.recv(24)[:4].decode("ascii", "replace")


def adb_closed(device) -> dict:
    listening = device.shell("su 0 cat /proc/net/tcp /proc/net/tcp6").splitlines()
    open_ports = [line for line in listening if ADB_IN_THE_DEVICE in line and " 0A " in line]
    # `nc -z` ends with 0 when somebody listens.
    from_an_app = device.shell(f"su {AN_APP} sh -c 'nc -z -w 2 127.0.0.1 5555; echo $?'").strip()
    stranger = greeted_as_a_stranger(int(device.serial.rsplit(":", 1)[1]))
    settings = {name: device.shell(f"settings get global {name}").strip()
                for name in ("adb_enabled", "development_settings_enabled", "adb_wifi_enabled")}
    usb = device.shell("getprop persist.sys.usb.config; getprop ro.adb.secure; getprop init.svc.adbd").split()
    # Android's own services begin after it; one that began later was ended with every connection it had.
    adbd, system = (int(ticks) for ticks in device.shell(BEGAN).split())
    return {"open_ports": open_ports, "from_an_app": from_an_app, "stranger": stranger, "settings": settings, "usb": usb,
            "began_ticks": {"adbd": adbd, "system_server": system},
            "expect": {"it ran through the boot": adbd < system,
                       "no port in the device": not open_ports, "an app does not reach it": from_an_app not in ("0", ""),
                       "a key is asked for": stranger == "AUTH",
                       "debugging is off": settings["adb_enabled"] == "0",
                       "developer options are off": settings["development_settings_enabled"] in ("0", "null")}}


def home_rows(tree: str) -> dict[int, list[int]]:
    """The icons and folders of the home screen, row by row: the middle of each row and of every icon in it, in pixels."""
    rows: dict[int, list[int]] = {}
    for node in ElementTree.fromstring(tree).iter("node"):
        if node.get("package") != "com.android.launcher3" or node.get("clickable") != "true" or len(node.findall(".//node")) > 1:
            continue
        if not (node.get("text") or node.get("content-desc")):
            continue
        left, top, right, bottom = map(int, re.findall(r"\d+", node.get("bounds")))
        rows.setdefault((top + bottom) // 2, []).append((left + right) // 2)
    return {middle: sorted(places) for middle, places in sorted(rows.items())}


def even(rows: dict[int, list[int]], width: int) -> bool:
    """Two rows of as many icons (a phone; a tablet has less in the upper one), each as far from the left edge as from the right, with equal steps."""
    def steady(places: list[int]) -> bool:
        steps = [after - before for before, after in zip(places, places[1:])]
        return len(places) > 1 and max(steps) - min(steps) <= 2 and abs(places[0] + places[-1] - width) <= 2
    return len(rows) == 2 and all(map(steady, rows.values())) and len(set(map(len, rows.values()))) == 1


def look(device) -> dict:
    installed = set(device.shell("pm list packages --user 0").replace("package:", "").split())
    apps = json.loads(SET.read_text(encoding="utf-8"))["apps"]
    picked = set(device.shell("getprop ro.boot.luzarix.apps").strip().split(",")) - {""}
    wanted = {app["package"] for app in apps if not app["optional"] or app["name"].lower() in picked}
    unasked = sorted(({app["package"] for app in apps} - wanted) & installed)
    roles = {role: device.shell(f"cmd role get-role-holders android.app.role.{role}").strip() for role in ROLES}
    gestures = device.shell("cmd overlay lookup android android:integer/config_navBarInteractionMode").strip()
    device.call("input.key", {"key": "KEY_HOMEPAGE", "action": "press"})
    drawn = until(lambda: "auncher" in device.shell("dumpsys window | grep -m1 mCurrentFocus"), 20)
    time.sleep(2)                       # the app that was open shrinks into its icon first
    width = int(re.search(r"(\d+)x\d+", device.shell("wm size"))[1])
    rows = home_rows(device.call("agent.ui.tree").get("xml", ""))
    return {"missing": sorted(wanted - installed), "unasked": unasked, "roles": roles, "gestures": gestures,
            "home_after_s": drawn, "home_rows": rows, "picture": device.screenshot("home"),
            "expect": {"the apps": wanted <= installed, "no app nobody picked": not unasked, "roles": roles == ROLES,
                       "gestures": gestures == "2", "home": drawn is not None, "no gap on the home screen": even(rows, width)}}


def first_boot(device) -> dict:
    """Android's network watchlist reads every app from end to end unless the agent is quicker (`watchlist.rs`)."""
    log = next(device.folder.glob(f"data/devices/{device.id}/logcat.log")).read_text(encoding="utf-8", errors="replace")
    said = [line[:150] for line in log.splitlines() if re.search(WATCHLIST, line)]
    return {"log": said, "expect": {"it is off": any("service is disabled" in line for line in said),
                                    "no app was read whole": not any("Start aggregating" in line for line in said)}}


CHECKS = {"first_boot": first_boot, "adb_closed": adb_closed, "look": look}
