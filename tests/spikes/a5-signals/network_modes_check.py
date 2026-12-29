# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5: the device's network, Wi-Fi with its own name or a mobile network of an operator.

Boots IMAGE_DIR once per mode and reports what Android sees: Wi-Fi SSID / mobile operator, network
generation, signal, data, Android's own internet validation. JSON report.
Usage: python network_modes_check.py IMAGE_DIR [wifi|mobile|none ...]
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import RUNTIME_LOG, SpikeDevice  # noqa: E402

MODES = {
    "wifi": {"mode": "wifi"},
    "mobile": {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}},
    "none": {"mode": "none"},
}


def check(image_dir: str, mode: str) -> dict:
    report = {"mode": mode}
    device = SpikeDevice(image_dir, adb_port=6630, name=f"a5-net-{mode}", network=MODES[mode])
    try:
        device.start()
        report["boot_s"] = device.boot_seconds
        time.sleep(45)
        report["lvmp_network"] = device.client.call("net.status")
        report["links"] = [l for l in device.shell("ip -br addr").splitlines() if "wlan" in l or "eth" in l]
        if mode in ("wifi", "none"):
            report["wifi"] = device.shell("cmd wifi status | grep -iE 'enabled|connected'").splitlines()[:3]
            report["sim"] = device.shell("getprop gsm.sim.state")
        else:
            report["operator"] = device.shell("getprop gsm.operator.alpha") + " / " + device.shell("getprop gsm.operator.numeric")
            report["sim"] = device.shell("getprop gsm.sim.state") + " / " + device.shell("getprop gsm.sim.operator.alpha")
            report["network_type"] = device.shell("getprop gsm.network.type")
            report["in_service"] = device.shell("dumpsys telephony.registry | grep -c 'mVoiceRegState=0(IN_SERVICE)'") != "0"
            report["signal"] = device.shell("dumpsys telephony.registry | grep -m1 -oE 'CellSignalStrength(Lte|Nr|Wcdma|Gsm): [a-z]+=-?[0-9]+ [a-z]+=-?[0-9]+' | tail -1")
            report["level"] = device.shell("dumpsys telephony.registry | grep -m1 -oE 'mLevel=[0-9]'")
            report["data"] = device.shell("dumpsys telephony.registry | grep -m2 -E 'mDataConnectionState|mDataConnectionNetworkType'").splitlines()
        report["dns"] = device.shell("ping -c 1 -W 3 connectivitycheck.gstatic.com 2>&1 | head -2").splitlines()
        default = (device.shell("dumpsys connectivity | grep -m1 'Active default network'").splitlines() or [""])[0]
        report["default_network"] = default
        report["internet"] = not default.endswith("none") and "time=" in "".join(report["dns"])
        shot = device.dir / f"{mode}.png"
        import subprocess
        png = subprocess.run(["adb", "-P", "5137", "-s", device.serial, "exec-out", "screencap", "-p"],
                             capture_output=True, timeout=60).stdout
        if png.startswith(b"\x89PNG"):
            shot.write_bytes(png)
            report["screenshot"] = str(shot)
        report["runtime_log"] = [l for l in (device.dir / RUNTIME_LOG).read_text(encoding="utf-8").splitlines()
                               if "network" in l or "modem" in l][-4:]
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    modes = sys.argv[2:] or list(MODES)
    print(json.dumps([check(sys.argv[1], mode) for mode in modes], indent=2, ensure_ascii=False))
