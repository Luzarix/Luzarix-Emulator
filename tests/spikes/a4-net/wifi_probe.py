# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Interim network probe: Wi-Fi (virt_wifi) over the single slirp NIC, by hand.

Runs the Cuttlefish `setup_wifi` on `buried_eth0`, enables Wi-Fi, connects to `VirtWifi` and
reports the interfaces, the Wi-Fi state, name resolution and Android's own validation.
Usage: python wifi_probe.py [IMAGE_DIR]
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

SETUP = "/apex/com.google.cf.wifi/bin/setup_wifi"


def main():
    report = {}
    device = SpikeDevice(sys.argv[1] if len(sys.argv) > 1 else None, adb_port=6620, name="a4-wifi")
    try:
        device.start()
        report["virtwifi_port"] = device.shell("getprop ro.vendor.virtwifi.port")
        report["modules"] = device.shell("lsmod | grep -iE 'virt_wifi|hwsim|cfg80211|mac80211' ; "
                                         "ls /vendor_dlkm/lib/modules /vendor/lib/modules 2>/dev/null | grep -iE 'virt|hwsim|80211'").splitlines()
        report["setup_wifi"] = device.shell(f"su 0 sh -c '{SETUP} --interface=buried_eth0; echo exit=$?' 2>&1 | tail -4")
        report["setup_log"] = device.shell("logcat -d | grep -iE 'setup_wifi|setup_network|virtwifi|NetworkInterface' | tail -6").splitlines()
        report["ip_add"] = device.shell("su 0 sh -c 'ip link set buried_eth0 up; ip link add link buried_eth0 name wlan0 "
                                        "type virt_wifi; echo exit=$?; ip link set wlan0 up' 2>&1").splitlines()
        report["links_after_setup"] = device.shell("ip -br link | grep -E 'wlan|eth'").splitlines()
        report["enable"] = device.shell("cmd wifi set-wifi-enabled enabled")
        time.sleep(10)
        report["scan"] = device.shell("cmd wifi list-scan-results | head -5").splitlines()
        report["connect"] = device.shell("cmd wifi connect-network VirtWifi open")
        time.sleep(20)
        report["status"] = device.shell("cmd wifi status | head -4").splitlines()
        report["addr"] = device.shell("ip -br addr show wlan0")
        report["dns"] = device.shell("ping -c 1 -W 3 connectivitycheck.gstatic.com 2>&1 | head -2").splitlines()
        report["validated"] = device.shell(
            "dumpsys connectivity | grep -m2 -oE 'NetworkAgentInfo\\{network\\{[0-9]+\\}[^}]*|VALIDATED'").splitlines()
        report["default"] = device.shell("dumpsys connectivity | grep -m1 'Active default network'")
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, ensure_ascii=False))
