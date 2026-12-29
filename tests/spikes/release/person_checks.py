# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The checks of `block_check.py` for what a person does in Android: opens pages and apps, locks the device with a finger."""

from __future__ import annotations

import re
import time

from device_checks import until

# The pages the start page of Android's Settings leads to.
PAGES = """WIRELESS WIFI BLUETOOTH NFC DATA_USAGE VPN APPLICATION MANAGE_ALL_APPLICATIONS MANAGE_DEFAULT_APPS NOTIFICATION
ZEN_MODE BATTERY_SAVER INTERNAL_STORAGE SOUND DISPLAY NIGHT_DISPLAY DREAM ACCESSIBILITY CAPTIONING SECURITY PRIVACY
LOCATION_SOURCE USER SYNC LOCALE INPUT_METHOD HARD_KEYBOARD DATE DEVICE_INFO APPLICATION_DEVELOPMENT""".split()
LAUNCHER = "cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER"
CRASHES = "logcat -b crash -d | grep -E 'Process: |Caused by: |: Unable to start'"
LOCKED = "dumpsys window | grep -m1 -oE 'isKeyguardShowing=[a-z]+'"
PIN = "2580"


def ended(device, line: str, wait: float) -> list[str]:
    """What crashed after `line`."""
    device.shell(f"logcat -b crash -c; {line} >/dev/null 2>&1")
    time.sleep(wait)
    return [found[31:240] for found in device.shell(CRASHES).splitlines()[:3]]


def pages(device) -> dict:
    """Every page of the Settings app and every app opens."""
    broken, unknown = {}, []
    for page in PAGES:
        action = f"android.settings.{page}_SETTINGS"
        if "unable to resolve" in device.shell(f"am start -a {action} 2>&1"):
            unknown.append(page)
            continue
        found = ended(device, f"am force-stop com.android.settings; am start -W -a {action}", 0.7)
        if found:
            broken[page] = found
    apps = [name.strip() for name in device.shell(LAUNCHER).splitlines() if "/" in name]
    for name in apps:
        found = ended(device, f"am start -W -n '{name}'", 2)
        if found:
            broken[name] = found
    device.shell("input keyevent HOME")
    return {"pages": len(PAGES) - len(unknown), "unknown": unknown, "apps": len(apps), "broken": broken,
            "expect": {"nothing ends": not broken}}


def tap(device, *names: str) -> None:
    for name in names:
        if not device.tap_text(name, 8):
            raise RuntimeError(f"no button {name!r}")
        time.sleep(1.5)


def add_finger(device, finger: int) -> int:
    """Through Android's own pages; the touches it took."""
    device.shell(f"locksettings set-pin {PIN}; am start -W -a android.settings.FINGERPRINT_ENROLL")
    if device.find_text("Enter your device PIN", 20) is None:
        raise RuntimeError("Android does not ask for the PIN")
    device.shell(f"sleep 1; input text {PIN}; input keyevent ENTER")
    if device.find_text("Set up your fingerprint", 20) is None:
        raise RuntimeError("no page about fingerprints after the PIN")
    while device.find_text("I AGREE", 1) is None:
        tap(device, "MORE")
    tap(device, "I AGREE")
    for touches in range(1, 25):
        device.call("biometric.touch", {"finger": finger})
        time.sleep(1.2)
        if finger in device.call("biometric.status")["enrolled"]:
            tap(device, "DONE")
            return touches
    raise RuntimeError("the finger was not added")


def finger(device) -> dict:
    """Needs `--may-sleep`: a finger is added, a strange one leaves the device locked and the right one opens it."""
    touches = add_finger(device, 1)
    device.shell("input keyevent HOME; input keyevent POWER")
    locked = until(lambda: device.shell(LOCKED).endswith("true"), 15)
    device.shell("input keyevent WAKEUP")
    time.sleep(1.5)
    device.call("biometric.touch", {"finger": 2})
    time.sleep(2)
    strange = device.shell(LOCKED)
    device.screenshot("strange-finger")
    device.call("biometric.touch", {"finger": 1})
    opened = until(lambda: device.shell(LOCKED).endswith("false"), 10, 0.3)
    counted = re.findall(r'"(accept|reject)":(\d+)', device.shell("dumpsys fingerprint | grep -m1 prints"))
    device.shell(f"locksettings clear --old {PIN}")
    return {"touches": touches, "locked_after_s": locked, "opened_after_s": opened, "counted": dict(counted),
            "expect": {"locks": locked is not None, "a strange finger": strange.endswith("true"),
                       "opens": opened is not None}}


LONG_CHECKS = {"pages": pages, "finger": finger}
