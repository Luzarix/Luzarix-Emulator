# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What games need (ADR 0042), for a device of the profile `performance`: `block_check.py --profile performance --only games`."""

from __future__ import annotations

import re
import time

SETTINGS = "am start -W -a android.settings.SETTINGS"
MODES = "dumpsys display | grep -m1 -o 'DisplayDeviceInfo{.*' | grep -o 'fps=[0-9.]*' | sort -u"
COMPOSER = "dumpsys SurfaceFlinger | grep -i -m6 -E 'vsyncPeriod|vsync-period|activeMode|refresh-rate'"
PAD = "dumpsys input | grep -m1 -A24 'Luzarix Gamepad'"
KEYS = "dumpsys input | grep -o 'keyCode=[A-Z_0-9]*([0-9]*)' | tail -40"


def gamepad(device) -> dict:
    """A press of A and one step down on the directional pad, as Android's own input service saw them."""
    device.shell(SETTINGS)
    time.sleep(1)
    before = device.shell(KEYS).count("BUTTON_A")
    device.call("input.gamepad", {"buttons": ["BTN_A"], "axes": {"ABS_X": 0.5, "ABS_GAS": 1}})
    time.sleep(0.2)
    device.call("input.gamepad", {"axes": {"ABS_HAT0Y": 1}})
    time.sleep(0.2)
    device.call("input.gamepad")
    time.sleep(0.5)
    keys = device.shell(KEYS)
    return {"described": device.shell(PAD).splitlines(), "keys": sorted(set(keys.split())),
            "pressed": keys.count("BUTTON_A") > before}


def games(device) -> dict:
    shown = device.call("display.info")["displays"][0]["refresh_hz"]
    modes = device.shell(MODES).split()
    pad = gamepad(device)
    sources = " ".join(pad["described"])
    rates = [round(float(rate)) for rate in re.findall(r"fps=([0-9.]+)", " ".join(modes))]
    return {"display_info_hz": shown, "modes": modes, "composer": device.shell(COMPOSER).splitlines(), "gamepad": pad,
            "power": device.call("vm.status").get("power"),
            "expect": {"Android's display has the rate": rates == [shown], "a gamepad": "GAMEPAD" in sources,
                       "with sticks": "JOYSTICK" in sources, "its button arrives": pad["pressed"],
                       "Linux names by place are refused":
                           device.refused("input.gamepad", {"buttons": ["BTN_NORTH"]}) == "invalid_params"}}


LONG_CHECKS = {"games": games}
