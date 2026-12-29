# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Interim network (crosvm slirp, patch 0006): does the guest reach the internet?

Boots a device, waits, then reports interfaces, routes, Wi-Fi state, name resolution and whether
Android validated the network (its own HTTP probe). JSON report.
Usage: python net_check.py [IMAGE_DIR]
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402


def main():
    report = {}
    device = SpikeDevice(sys.argv[1] if len(sys.argv) > 1 else None, adb_port=6610, name="a4-net")
    try:
        device.start()
        report["boot_s"] = device.boot_seconds
        time.sleep(30)
        report["links"] = device.shell("ip -br addr").splitlines()
        report["routes"] = device.shell("ip route show table all | grep -v 'local\\|broadcast' | head -8").splitlines()
        report["wifi"] = device.shell("cmd wifi status | head -6").splitlines()
        report["dns"] = device.shell("ping -c 1 -W 3 connectivitycheck.gstatic.com 2>&1 | head -2").splitlines()
        report["validated"] = device.shell("dumpsys connectivity | grep -m3 -oE 'VALIDATED|PARTIAL_CONNECTIVITY|NOT_VALIDATED|Captive'").splitlines()
        report["default_network"] = device.shell("dumpsys connectivity | grep -m2 -iE 'Active default network|NetworkAgentInfo\\{'").splitlines()
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, ensure_ascii=False))
