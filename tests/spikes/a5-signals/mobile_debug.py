# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5 debug: why mobile data does not come up."""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402


def main():
    report = {}
    device = SpikeDevice(sys.argv[1], adb_port=6650, name="a5-mobile-debug",
                         network={"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}})
    try:
        device.start()
        report["started"] = True
        time.sleep(40)
        report["settings"] = device.shell("settings list global | grep -iE 'mobile_data|data_roaming|airplane'").splitlines()
        report["apn"] = device.shell("content query --uri content://telephony/carriers/preferapn").splitlines()[:2]
        report["data_state_before"] = device.shell("dumpsys telephony.registry | grep -m1 mDataConnectionState")
        report["dsmgr"] = device.shell("dumpsys phone | grep -iE 'isDataEnabled|mIsDataEnabled|DataEnabledOverride|userDataEnabled' | head -6").splitlines()
        report["enable"] = device.shell("svc data enable; echo rc=$?")
        time.sleep(15)
        report["data_state_after"] = device.shell("dumpsys telephony.registry | grep -m1 mDataConnectionState")
        report["links"] = device.shell("ip -br addr show buried_eth0")
        report["default"] = device.shell("dumpsys connectivity | grep -m1 'Active default network'")
        report["ping"] = device.shell("ping -c 1 -W 3 connectivitycheck.gstatic.com 2>&1 | head -2").splitlines()
        report["apns"] = device.shell("content query --uri content://telephony/carriers --projection numeric:apn:type:carrier_enabled:edited --where \"numeric LIKE '250%'\"").splitlines()[:4]
        report["dnc"] = device.shell("logcat -d -b radio | grep -E 'DNC-0|DPM-0' | grep -iE 'disallow|reason|no data profile|evaluat|setup|profile' | tail -12").splitlines()
        report["switcher"] = device.shell("logcat -d -b radio | grep -iE 'PhoneSwitcher|default data|setDefaultDataSubId|DataEvaluation|Data network evaluation|disallowed' | tail -14").splitlines()
        report["subs"] = device.shell("dumpsys isub | grep -iE 'defaultData|mDefaultDataSubId|Default data|sub_id=|iccId=' | head -8").splitlines()
        modem_log = (device.dir / "modem.log").read_text(encoding="utf-8").splitlines()
        report["modem_data"] = [l for l in modem_log if "CGD" in l or "CGACT" in l or "CGCONTRDP" in l][:8]
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, ensure_ascii=False))
