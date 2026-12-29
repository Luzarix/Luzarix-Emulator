# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5 GNSS: a fix set through LVMP arrives on the guest's /dev/gnss1 as NMEA.

Sets a position with LVMP `gnss.location.set`, then asks /dev/gnss1 the way the GNSS HAL does
(`CMD_GET_LOCATION`) and prints what came back, plus the HAL service state. JSON report.
Usage: python gnss_check.py [IMAGE_DIR]
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

ASK = ("su 0 sh -c 'exec 3<>/dev/gnss1; printf CMD_GET_LOCATION >&3; sleep 1; "
       "timeout 2 dd bs=4096 count=1 <&3 2>/dev/null'")


def main():
    report = {}
    device = SpikeDevice(sys.argv[1] if len(sys.argv) > 1 else None, adb_port=6600, name="a5-gnss")
    try:
        device.start()
        report["boot_s"] = device.boot_seconds
        report["set"] = device.client.call("gnss.location.set", {"latitude": 55.7558, "longitude": 37.6173,
                                                                 "altitude_m": 150, "satellites": 11})
        report["device_nodes"] = device.shell("ls -l /dev/gnss0 /dev/gnss1")
        report["answer"] = device.shell(ASK).splitlines()
        report["hal"] = device.shell("getprop init.svc.vendor.gnss-default")
        report["location_enabled"] = device.shell("cmd location is-location-enabled")
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, ensure_ascii=False))
