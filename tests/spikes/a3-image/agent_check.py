# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""WU-A3-05: luzarix-agent v1 end to end.

Boots IMAGE_DIR on `luzvm` and drives the agent only through LVMP (no ADB in the path): health, clock
sync, time zone, a prop; then reads the results back over ADB to check them, and the agent's process
domain. Prints a JSON report.
Usage: python agent_check.py IMAGE_DIR
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402


def lvmp(device, method, params=None):
    try:
        return device.client.call(method, params or {})
    except Exception as error:
        return f"{type(error).__name__}: {error}"


def main():
    report = {"image": sys.argv[1]}
    device = SpikeDevice(sys.argv[1], adb_port=6570, name="a3-agent")
    try:
        device.start()
        report["boot_s"] = device.boot_seconds
        for _ in range(30):
            health = lvmp(device, "agent.health")
            if isinstance(health, dict) and health.get("connected"):
                break
            time.sleep(2)
        report["health"] = health
        report["time_sync"] = lvmp(device, "vm.time.sync")
        report["timezone"] = lvmp(device, "agent.timezone.set", {"timezone": "Europe/Berlin"})
        report["prop"] = lvmp(device, "agent.prop.apply", {"props": {"persist.luzarix.check": "ok"}})
        report["prop_refused"] = lvmp(device, "agent.prop.apply", {"props": {"ro.secure": "0"}})
        time.sleep(1)
        report["guest"] = {
            "timezone": device.shell("getprop persist.sys.timezone"),
            "prop": device.shell("getprop persist.luzarix.check"),
            "ime_with_keyboard": device.shell("settings get secure show_ime_with_hard_keyboard"),
            "clock_offset_s": round(float(device.shell("date +%s.%N")) - time.time(), 3),
            "agent_process": device.shell("ps -AZ | grep luzarix-agentd"),
            "agent_log": device.shell("su 0 dmesg | grep luzarix-agentd | tail -5"),
        }
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, ensure_ascii=False))
