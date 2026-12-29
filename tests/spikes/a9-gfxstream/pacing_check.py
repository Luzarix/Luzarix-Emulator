# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Frame pacing of a GPU device (WU-A9-04): what frames cost when somebody watches and when nobody does.

    python tests/spikes/a9-gfxstream/pacing_check.py --crosvm <pack>/crosvm.exe --consumer <texture_check.exe>

Windows of 30 s: home idle without a consumer, Settings scrolling without a consumer, the same scrolling with a
texture consumer (the manager's way of reading), home idle with the consumer. Per window: frames published to the
ring per second, guest and host CPU (cores), the device's GPU 3D load, and the frames the consumer received.
Report: `<dev root>/reports/a9-pacing-<date>[-tag].json`.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE))
from spike_device import SpikeDevice  # noqa: E402
import gpu_check  # noqa: E402

REPORTS = dev_path("reports")
WINDOW_S = 30
W, H = 720, 1280
SCROLL = (f"for i in $(seq 25); do cmd input swipe {W // 2} {H * 3 // 4} {W // 2} {H // 4} 250; sleep 0.3; "
          f"cmd input swipe {W // 2} {H // 4} {W // 2} {H * 3 // 4} 250; sleep 0.3; done")


def window(device: SpikeDevice, name: str, action=None, consumer: str | None = None) -> dict:
    ring = gpu_check.frames.Ring(rf"Local\luzarix-frames-{device.uuid}-0")
    before = ring.published
    result = gpu_check.measure_window(device, WINDOW_S, action, consumer, f"pacing-{name}")
    result["published_per_s"] = round((ring.published - before) / result["seconds"], 1)
    result.pop("frames", None)
    print(json.dumps({"window": name, **result}), flush=True)
    return {"window": name, **result}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--crosvm", required=True)
    parser.add_argument("--consumer", required=True)
    parser.add_argument("--tag", default="")
    args = parser.parse_args()
    REPORTS.mkdir(parents=True, exist_ok=True)
    gpu_check.GpuCounters.baseline_mb = gpu_check.adapter_baseline_mb()
    report: dict = {"date": date.today().isoformat(), "windows": []}
    device = SpikeDevice(adb_port=6567, name="a9-pacing", crosvm=args.crosvm, graphics="gpu")
    try:
        device.start(boot_timeout=600)
        device.shell("svc power stayon true; settings put system screen_off_timeout 1800000; "
                     "locksettings set-disabled true; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        time.sleep(45)
        device.shell("input keyevent HOME")
        time.sleep(5)
        windows = report["windows"]
        windows.append(window(device, "idle"))
        device.shell("am start -W -a android.settings.SETTINGS")
        time.sleep(3)
        windows.append(window(device, "scroll", lambda: device.shell(SCROLL, timeout=300)))
        windows.append(window(device, "scroll-consumer", lambda: device.shell(SCROLL, timeout=300), args.consumer))
        device.shell("input keyevent HOME")
        time.sleep(5)
        windows.append(window(device, "idle-consumer", None, args.consumer))
    except BaseException as error:
        report["error"] = repr(error)
        raise
    finally:
        out = REPORTS / f"a9-pacing-{report['date']}{'-' + args.tag if args.tag else ''}.json"
        out.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        device.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
