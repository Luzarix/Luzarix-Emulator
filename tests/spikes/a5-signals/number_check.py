# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5: the device's own phone number on its SIM.

Boots IMAGE_DIR on a mobile network of Russia with a phone number in `device.json`
(`network.mobile.number`) and reads what Android has: the line-1 number of the SIM records
(radio log), the number on Settings → About phone (UI dump + screenshot in `<dev root>/scratch/showcase`) and the
runtime's `net.status`. JSON report. Usage: python number_check.py IMAGE_DIR [NUMBER]
"""

import json
import re
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

DEFAULT_NUMBER = "+79161234567"
SHOTS = dev_path("scratch", "showcase")              # outside the device folder (spike disks go)


def main(image_dir: str, number: str) -> dict:
    report = {"number": number}
    network = {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g", "number": number}}
    device = SpikeDevice(image_dir, adb_port=6940, name="a5-number", network=network)
    try:
        device.start()
        time.sleep(30)
        report["net_status"] = device.client.call("net.status").get("mobile")
        report["radio_log"] = device.shell(
            "logcat -d -b radio | grep -iE 'msisdn|getLine1Number' | tail -4").splitlines()
        device.shell("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; "
                     "am start -a android.settings.DEVICE_INFO_SETTINGS")
        time.sleep(8)
        dump = device.shell("uiautomator dump /sdcard/about.xml >/dev/null && cat /sdcard/about.xml")
        texts = re.findall(r'text="([^"]*)"', dump)
        digits = re.sub(r"\D", "", number)
        report["about_phone_texts"] = [t for t in texts if re.sub(r"\D", "", t).endswith(digits[-7:]) or
                                       "Phone number" in t or "Unknown" in t][:6]
        png = subprocess.run(["adb", "-P", "5137", "-s", device.serial, "exec-out", "screencap", "-p"],
                             capture_output=True, timeout=60).stdout
        if png.startswith(bytes([0x89]) + b"PNG"):
            SHOTS.mkdir(parents=True, exist_ok=True)
            (SHOTS / "6-about-phone-number.png").write_bytes(png)
            report["screenshot"] = str(SHOTS / "6-about-phone-number.png")
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else DEFAULT_NUMBER), indent=2,
                     ensure_ascii=False))
