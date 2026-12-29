# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5: a route played point by point moves the device consistently.

Boots IMAGE_DIR on a mobile network of Russia, reports where the device starts (its own spot in
Moscow, not the Cuttlefish default), then plays fixes northwards at walking pace without speed or
bearing (as the engine's route player does) and reports the speed / course of the NMEA the guest
reads and the motion model that follows; then a jump to another city. JSON report.
Usage: python route_motion_check.py IMAGE_DIR
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

NETWORK = {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}}
READ_FIX = ("su 0 sh -c 'printf CMD_GET_LOCATION > /dev/gnss1; timeout 2 cat /dev/gnss1' | grep -m2 -E 'GPGGA|GPRMC'")


def main(image_dir: str) -> dict:
    report = {}
    device = SpikeDevice(image_dir, adb_port=6750, name="a5-route", network=NETWORK)
    try:
        device.start()
        lvmp = device.client
        report["start"] = json.loads((device.dir / "location.json").read_text(encoding="utf-8"))
        report["start_nmea"] = device.shell(READ_FIX).splitlines()
        lat, lon = report["start"]["latitude"], report["start"]["longitude"]
        for step in range(8):
            lvmp.call("gnss.location.set", {"latitude": lat + step * 0.0000126, "longitude": lon})  # 1.4 m/s north
            time.sleep(1.0)
        report["walking_nmea"] = device.shell(READ_FIX).splitlines()
        report["walking_motion"] = lvmp.call("sensor.model.status")
        lvmp.call("gnss.location.set", {"latitude": 59.9343, "longitude": 30.3351})                # St Petersburg
        time.sleep(1.0)
        report["jump_motion"] = lvmp.call("sensor.model.status")
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=2, ensure_ascii=False))
