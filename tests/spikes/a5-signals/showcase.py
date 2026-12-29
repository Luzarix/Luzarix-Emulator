# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5/A6: screenshots of what a user of the phone sees.

Boots IMAGE_DIR on a mobile network of Russia and takes screenshots into OUT_DIR: the lock screen,
the quick settings (operator, generation, battery), the battery settings page, the SIM status page,
and the home screen during an incoming call. Usage: python showcase.py IMAGE_DIR OUT_DIR
"""

import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

NETWORK = {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}}


def shot(device: SpikeDevice, out: Path, name: str) -> None:
    png = subprocess.run(["adb", "-P", "5137", "-s", device.serial, "exec-out", "screencap", "-p"],
                         capture_output=True, timeout=60).stdout
    if png.startswith(b"\x89PNG"):
        (out / f"{name}.png").write_bytes(png)


def main(image_dir: str, out_dir: str) -> None:
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    device = SpikeDevice(image_dir, adb_port=6870, name="showcase", network=NETWORK)
    try:
        device.start()
        time.sleep(40)
        lvmp = device.client
        lvmp.call("battery.set", {"level": 64, "plugged": "none", "auto": False})
        time.sleep(3)
        device.shell("input keyevent KEYCODE_WAKEUP")
        time.sleep(1)
        shot(device, out, "1-lock-screen")
        device.shell("wm dismiss-keyguard; input swipe 360 900 360 300 300")
        time.sleep(2)
        device.shell("cmd statusbar expand-settings")
        time.sleep(3)
        shot(device, out, "2-quick-settings")
        device.shell("cmd statusbar collapse; am start -a android.intent.action.POWER_USAGE_SUMMARY")
        time.sleep(5)
        shot(device, out, "3-battery")
        device.shell("am start -n com.android.settings/.Settings\\$SimStatusActivity 2>/dev/null || "
                     "am start -a android.settings.DEVICE_INFO_SETTINGS")
        time.sleep(5)
        shot(device, out, "4-sim-status")
        device.shell("input keyevent KEYCODE_HOME")
        time.sleep(2)
        lvmp.call("modem.call", {"operation": "incoming", "number": "+79001112233"})
        time.sleep(4)
        shot(device, out, "5-incoming-call")
        lvmp.call("modem.call", {"operation": "end", "number": "+79001112233"})
        print(lvmp.call("net.status"))
    finally:
        device.stop()


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
