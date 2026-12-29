# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5: the board's battery.

Boots IMAGE_DIR and reports what the guest sees of the goldfish battery fed by the host model:
power supplies in sysfs (path, labels, values), Android's battery service and BatteryManager, then
the effect of LVMP `battery.set` (level, charger). JSON report.
Usage: python battery_check.py IMAGE_DIR
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import RUNTIME_LOG, SpikeDevice  # noqa: E402

SYSFS = ("for d in /sys/class/power_supply/*; do echo \"$d -> $(readlink -f $d)\"; cat $d/uevent; done; "
         "ls -Z /sys/class/power_supply/battery/ | head -5")
SERVICE = "dumpsys battery | grep -E 'AC powered|status|health|level|voltage|temperature|Charge counter|current'"


def guest(device: SpikeDevice) -> dict:
    return {
        "sysfs": device.shell(f"su 0 sh -c '{SYSFS}'").splitlines(),
        "service": device.shell(SERVICE).splitlines(),
        "capacity_property": device.shell("cmd battery get level 2>/dev/null; "
                                          "dumpsys batteryproperties 2>/dev/null | head -5").splitlines(),
    }


def main(image_dir: str) -> dict:
    report = {}
    device = SpikeDevice(image_dir, adb_port=6700, name="a5-battery")
    try:
        device.start()
        time.sleep(15)
        lvmp = device.client
        report["host"] = lvmp.call("battery.status")
        report["guest"] = guest(device)
        report["set"] = lvmp.call("battery.set", {"level": 42, "plugged": "none", "auto": False})
        time.sleep(4)
        report["guest_after_set"] = guest(device)
        report["plug"] = lvmp.call("battery.set", {"plugged": "ac"})
        time.sleep(4)
        report["guest_after_plug"] = guest(device)["service"]
        report["capacity_api"] = device.shell("cmd battery get level; dumpsys batterystats --charged 2>/dev/null "
                                              "| grep -m1 -i 'Capacity:'").splitlines()
        report["crashes"] = device.shell("logcat -d -b crash | grep -c 'health-service'")
        report["denials"] = device.shell("dmesg | grep -i 'avc: denied' | grep -iE 'health|batteryinfo|power_supply'"
                                         " | tail -5").splitlines()
        report["health_log"] = device.shell("logcat -d | grep -iE 'healthd|health-service|BatteryMonitor' "
                                            "| tail -6").splitlines()
        report["runtime_log"] = [l for l in (device.dir / RUNTIME_LOG).read_text(encoding="utf-8").splitlines()
                               if "battery" in l][-4:]
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=2, ensure_ascii=False))
