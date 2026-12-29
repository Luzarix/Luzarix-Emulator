# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5 probe: what the guest has for a battery.

Boots IMAGE_DIR and reports the power supplies, the health HAL, the battery service state and the
kernel modules a virtual battery could use. JSON report.
Usage: python battery_probe.py IMAGE_DIR
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

COMMANDS = {
    "power_supply": "ls /sys/class/power_supply/ 2>&1; for d in /sys/class/power_supply/*; do echo $d; "
                    "cat $d/type $d/capacity $d/status 2>/dev/null; done",
    "health_services": "ps -A -o NAME | grep -iE 'health|charger' ; getprop | grep -iE 'health|battery' | head -10",
    "health_binaries": "ls -la /vendor/bin/hw/ | grep -i health; ls /apex | grep -i health",
    "battery": "dumpsys battery",
    "modules_goldfish": "ls /vendor_dlkm/lib/modules /vendor/lib/modules /lib/modules 2>/dev/null | grep -iE "
                        "'goldfish|battery|power|test_power' | head -20",
    "lsmod": "lsmod | grep -iE 'goldfish|battery|power' ",
    "acpi": "ls /sys/bus/acpi/devices/ 2>/dev/null | head -40",
    "kernel_config": "zcat /proc/config.gz 2>/dev/null | grep -iE 'BATTERY|GOLDFISH|POWER_SUPPLY|TEST_POWER' | head -20",
    "health_strings": "for f in /vendor/bin/hw/*health* /apex/*health*/bin/hw/*; do echo $f; done 2>/dev/null",
}


def main(image_dir: str) -> dict:
    report = {}
    device = SpikeDevice(image_dir, adb_port=6690, name="a5-battery-probe")
    try:
        device.start()
        time.sleep(10)
        for name, command in COMMANDS.items():
            report[name] = device.shell(f"su 0 sh -c \"{command}\"" if "'" not in command else command,
                                        timeout=60).splitlines()[:40]
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=2, ensure_ascii=False))
