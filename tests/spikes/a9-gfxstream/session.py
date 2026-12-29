# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A device kept running for manual checks (WU-A9): boots on `luzvm` with a graphics mode, prints its ring and ADB
serial, and stops when the file `<device dir>/stop` appears (or after `--minutes`).

    python tests/spikes/a9-gfxstream/session.py --mode gpu --crosvm <pack>/crosvm.exe [--minutes 30]
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=("guest-cpu", "gpu", "host-cpu"), default="gpu")
    parser.add_argument("--crosvm")
    parser.add_argument("--minutes", type=float, default=30)
    args = parser.parse_args()
    device = SpikeDevice(adb_port=6562, name=f"a9-session-{args.mode}", crosvm=args.crosvm, graphics=args.mode)
    try:
        device.start(boot_timeout=420)
        device.shell("svc power stayon true; settings put system screen_off_timeout 1800000; "
                     "locksettings set-disabled true; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        print(json.dumps({"boot_s": device.boot_seconds, "serial": device.serial, "dir": str(device.dir),
                          "ring": rf"Local\luzarix-frames-{device.uuid}-0"}), flush=True)
        stop, end = device.dir / "stop", time.time() + args.minutes * 60
        while not stop.exists() and time.time() < end:
            time.sleep(1)
    finally:
        device.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
