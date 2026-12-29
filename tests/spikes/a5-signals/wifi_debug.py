# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5 debug: Wi-Fi with the device's own SSID after the agent's network.setup."""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402


def main():
    report = {}
    device = SpikeDevice(sys.argv[1], adb_port=6640, name="a5-wifi-debug", network={"mode": "wifi"})
    try:
        device.start()
        time.sleep(30)
        report["network"] = device.client.call("net.status")
        report["module"] = device.shell("lsmod | grep virt_wifi")
        report["links"] = device.shell("ip -br link | grep -E 'wlan|eth'").splitlines()
        report["scan"] = device.shell("cmd wifi start-scan; sleep 6; cmd wifi list-scan-results").splitlines()[:4]
        report["saved"] = device.shell("cmd wifi list-networks").splitlines()[:4]
        report["supplicant"] = device.shell("logcat -d | grep -iE 'wpa_supplicant|WifiClientModeImpl|SupplicantStaIface' | grep -iE 'connect|assoc|fail|error|ssid' | tail -8").splitlines()
        report["up"] = device.shell("su 0 ip link set wlan0 up; sleep 1; ip -br link show wlan0")
        report["connect"] = device.shell(f"cmd wifi connect-network {report['network']['ssid']} open")
        time.sleep(20)
        report["status_after"] = device.shell("cmd wifi status | grep -iE 'connected'")
        report["default"] = device.shell("dumpsys connectivity | grep -m1 'Active default network'")
        report["dmesg"] = device.shell("su 0 dmesg | grep -iE 'virt_wifi|wlan0|module' | tail -6").splitlines()
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, ensure_ascii=False))
