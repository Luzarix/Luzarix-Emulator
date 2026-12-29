# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5 debug: the board health HAL's crash."""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402


def main(image_dir: str) -> dict:
    report = {}
    device = SpikeDevice(image_dir, adb_port=6710, name="a5-battery-debug")
    try:
        device.start()
        time.sleep(20)
        report["crash"] = device.shell("logcat -d -b crash | grep -E 'F DEBUG|signal|fault addr|#0' | head -40"
                                       ).splitlines()
        report["first_log"] = device.shell("logcat -d | grep -iE 'health' | head -20").splitlines()
        report["service"] = device.shell("getprop init.svc.vendor.health-cuttlefish; "
                                         "getprop init.svc_debug_pid.vendor.health-cuttlefish").splitlines()
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=2, ensure_ascii=False))
