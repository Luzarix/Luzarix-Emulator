# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The checks of `block_check.py` for what a device feels: battery, position, motion, network, phone, processor share."""

from __future__ import annotations

import re
import time

from device_checks import ANDROID_ROTATION, SETTINGS, until

GNSS = ("su 0 sh -c 'exec 3<>/dev/gnss1; echo CMD_GET_LOCATION >&3; timeout 2 dd bs=4096 count=1 <&3 2>/dev/null'")
SENSORS = "dumpsys sensorservice | grep -A 12 -i 'accelerometer.*last' | tail -3"
GIVEN = "MiB given back"
# Why a picture stays as it is: what the window manager was asked for and what holds it back.
TURN_STATE = ("dumpsys window displays | grep -E 'Rotation|Orientation|FocusedApp' | head -20; "
              "settings get system user_rotation; settings get system accelerometer_rotation; "
              "logcat -d -t 2000 | grep -iE 'rotation|orientation|transition' | tail -20")
CALL_STATE = "dumpsys telephony.registry | grep -m1 -oE 'mCallState=[0-9]'"
ZONE = "Europe/Moscow"                  # of the check's operator (`--network mobile`: Russia)
CALL_SCREEN = "dumpsys notification | grep -c 'NotificationRecord.*org.fossify.phone'"


def battery(device) -> dict:
    device.call("battery.set", {"level": 42, "plugged": "none", "auto": False})
    level = until(lambda: "level: 42" in device.shell("dumpsys battery"), 10, 0.5)
    device.call("battery.set", {"plugged": "ac"})
    plugged = until(lambda: "AC powered: true" in device.shell("dumpsys battery"), 10, 0.5)
    device.call("battery.set", {"auto": True})
    return {"level_after_s": level, "plugged_after_s": plugged, "status": device.call("battery.status"),
            "expect": {"level": level is not None, "charger": plugged is not None}}


def position(device) -> dict:
    device.call("gnss.location.set", {"latitude": 55.7558, "longitude": 37.6173, "altitude_m": 150, "satellites": 11})
    answer = device.shell(GNSS)
    fixes = re.findall(r"\$G[NP]RMC[^\r\n]*", answer) or re.findall(r"\$G[NP]GGA[^\r\n]*", answer)
    return {"answer": answer.splitlines()[-6:],
            "expect": {"the place arrives": any("5545.3" in fix and "03737.0" in fix for fix in fixes)}}


def motion(device) -> dict:
    """Lying on the table, then held in a hand: gravity turns from one axis to two."""
    seen = {}
    for model in ("table", "hand"):
        device.call("sensor.model.set", {"model": model})
        time.sleep(2)
        seen[model] = device.call("sensor.model.status")
    device.call("sensor.model.set", {"model": "auto"})
    return {"seen": seen, "service": device.shell(SENSORS).splitlines(),
            "expect": {"models": all(seen[model].get("model") == model for model in seen)}}


def conditions(device) -> dict:
    def asked() -> str:
        # A name nobody asked for before: Android keeps the answers it has.
        return device.shell(f"ping -c 1 -W 2 check{time.time_ns()}.github.io 2>&1 | head -1")

    device.call("net.conditions.set", {"offline": True})
    refused = asked()
    device.call("net.conditions.set", {"offline": False})
    names = until(lambda: asked().startswith("PING"), 30)
    return {"status": device.call("net.conditions.status"), "stats": device.call("net.stats"), "offline": refused,
            "names_after_s": names,
            "expect": {"offline": not refused.startswith("PING"), "names again": names is not None}}


def phone(device) -> dict:
    """Needs `--network mobile`: a text message with Cyrillic letters and a call that is answered and ended."""
    if device.call("net.status")["mode"] != "mobile":
        return {"skipped": "the device has no mobile network", "expect": {}}
    service = until(lambda: "mVoiceRegState=0(IN_SERVICE)" in device.shell("dumpsys telephony.registry"), 60)
    operator = device.shell("getprop gsm.operator.alpha; getprop gsm.operator.numeric; getprop gsm.network.type")
    zone = until(lambda: device.shell("getprop persist.sys.timezone").strip() == ZONE, 30)
    device.call("modem.sms.deliver", {"sender": "+79001234567", "text": "Код подтверждения: 4821"})
    inbox = "content query --uri content://sms/inbox --projection address:body"
    message = until(lambda: "Код подтверждения: 4821" in device.shell(inbox), 20)
    states = []
    caller = {"number": "+79001112233"}
    device.call("modem.call", {"operation": "incoming", **caller})
    states.append(until(lambda: device.shell(CALL_STATE).endswith("1"), 10))
    # The banner or the full screen of the phone app: a call that only rings cannot be taken.
    screen = until(lambda: device.shell(CALL_SCREEN) not in ("", "0"), 15)
    time.sleep(1)                       # the banner slides in, the picture is for people
    picture = device.screenshot("incoming-call")
    device.shell("input keyevent KEYCODE_CALL")
    states.append(until(lambda: device.shell(CALL_STATE).endswith("2"), 10))
    device.call("modem.call", {"operation": "end", **caller})
    states.append(until(lambda: device.shell(CALL_STATE).endswith("0"), 10))
    return {"service_after_s": service, "operator": operator.splitlines(), "zone_after_s": zone,
            "message_after_s": message,
            "ringing_answered_ended_s": states, "call_on_screen_after_s": screen, "picture": picture,
            "expect": {"in service": service is not None, "the operator's time zone": zone is not None,
                       "message": message is not None, "call": None not in states,
                       "call on the screen": screen is not None}}


def lies_wide(device) -> bool:
    """Whether the page itself has turned: it is laid out anew some time after Android's display turned."""
    page = re.search(r'bounds="\[0,0\]\[(\d+),(\d+)\]"', device.call("agent.ui.tree").get("xml", ""))
    return page is not None and int(page[1]) > int(page[2])


def at_rest(device, text: str, limit: float) -> tuple[float | None, list[int] | None]:
    """Seconds until the element stands still on the turned page, and its place: while the page turns, the tree gives
    places on the way, off the picture too."""
    places: list[list[int] | None] = [None]

    def rests() -> bool:
        places.append(device.find_text(text, 0) if lies_wide(device) else None)
        return places[-1] is not None and places[-1] == places[-2]

    after = until(rests, limit, 0.5)
    return after, places[-1] if after is not None else None


def turned_touch(device) -> dict:
    """In landscape a touch lands where the picture shows the element (the table of docs/lvmp.md, `turns` 1)."""
    # Their search is an app of its own and would stay in front.
    device.shell(f"am force-stop com.android.settings.intelligence; am force-stop com.android.settings; {SETTINGS}")
    answer = device.call("display.rotate", {"rotation": "landscape"})["turns"]
    turned = until(lambda: "ROTATION_90" in device.shell(ANDROID_ROTATION), 10, 0.3)
    rested, bounds = at_rest(device, "Connected devices", 30)
    why = [] if None not in (turned, rested) else device.shell(TURN_STATE, 60).splitlines()
    panel = device.call("display.info")["displays"][0]
    opened = None
    if bounds:
        # The upright picture is as wide as the panel is high: panel x = 1 - v, panel y = u.
        point = {"pointer": 0, "x": panel["width"] - 1 - (bounds[1] + bounds[3]) // 2, "y": (bounds[0] + bounds[2]) // 2}
        device.call("input.touch", {"events": [{"action": "down", **point}, {"action": "up", **point}]})
        opened = until(lambda: bool(device.find_text("Pair new device", 0)), 10, 0.5)
    device.screenshot("turned-touch")
    device.call("display.rotate", {"rotation": "portrait"})
    time.sleep(1)
    device.call("display.rotate", {"rotation": None})
    return {"answer": answer, "turned_after_s": turned, "page_rests_after_s": rested, "why": why, "element": bounds,
            "opened_after_s": opened,
            "expect": {"Android turned": turned is not None, "the page turned": rested is not None,
                       "the element opens": opened is not None}}


def power(device) -> dict:
    shares = {}
    for mode in ("performance", "eco", "balanced"):
        device.call("vm.power_mode.set", {"mode": mode})
        shares[mode] = device.call("vm.status").get("power")
    device.call("vm.power_mode.set", {"mode": None})
    return {"shares": shares, "expect": {"modes": all(share and share.get("mode") == mode
                                                      for mode, share in shares.items())}}


def idle(device) -> dict:
    """ADR 0039: left alone on a computer that runs short, the device gives Android's file cache back and closes no app."""
    device.shell("for app in com.android.settings org.fossify.contacts org.fossify.gallery; do monkey -p $app 1; done "
                 ">/dev/null 2>&1; input keyevent HOME")
    device.adb("disconnect", device.serial)                 # an open ADB session counts as use
    names = {line.split()[-1] for line in device.shell("ps -A -o NAME").splitlines() if "." in line}
    before = device.call("vm.stats")["memory"]["host_resident_mib"]
    asked = device.log().count(GIVEN)                       # not asked again within ten minutes
    given = until(lambda: device.log().count(GIVEN) > asked, 760 if asked else 130, 5)
    time.sleep(15)
    after = device.call("vm.stats")["memory"]["host_resident_mib"]
    device.connect_adb()
    ended = names - {line.split()[-1] for line in device.shell("ps -A -o NAME").splitlines()}
    said = [line for line in device.log().splitlines() if GIVEN in line]
    return {"before_mib": before, "after_mib": after, "given_after_s": given, "said": said[-1:], "ended": sorted(ended),
            "power": device.call("vm.status").get("power"),
            "expect": {"given back": given is not None, "less memory": after < before}}


CHECKS = {"battery": battery, "position": position, "motion": motion, "touch": turned_touch, "power": power,
          "phone": phone, "conditions": conditions}
# Two minutes of waiting: only when `--only` names it.
LONG_CHECKS = {"idle": idle}
