# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Video memory of GPU devices (WU-A9-05): the adapter's dedicated VRAM in use, against a baseline taken before the
devices start, step by step through a scenario.

    python tests/spikes/a9-gfxstream/vram_check.py --crosvm <runtime pack>/crosvm.exe [--devices N] [--tag T]

Measure on the adapter, not per process: Windows' `GPU Process Memory\\Dedicated Usage` counts every import of a
shared allocation into another VkDevice of the process (gfxstream imports each ColorBuffer into the guest's devices)
and never takes it back, so it grows with every app start although the GPU holds no more memory (ADR-free finding
2026-12-05: an exported 8 MB allocation imported 20 times shows +320 MB per process, +0 MB on the adapter).
The adapter counter includes every program of the host: keep the host otherwise quiet; each step is the median of
5 one-second samples.
Steps per device: home after boot, Settings, the notification shade, three more apps, home, the apps stopped,
Settings opened and stopped 3 times. Report: `<dev root>/reports/a9-vram-<date>[-tag].json`.
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import statistics
import subprocess
import sys
import time
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

REPORTS = dev_path("reports")
APPS = ("com.android.settings", "com.android.deskclock", "com.android.contacts", "com.android.calculator2")


def adapter_mb(samples: int = 5) -> float:
    """Dedicated VRAM in use on the busiest adapter, MB (median of one-second samples)."""
    out = subprocess.run(["typeperf", r"\GPU Adapter Memory(*)\Dedicated Usage", "-sc", str(samples)],
                         capture_output=True, text=True, timeout=60).stdout
    values = []
    for row in [r for r in csv.reader(io.StringIO(out)) if len(r) > 2][1:]:
        numbers = []
        for value in row[1:]:
            try:
                numbers.append(float(value))
            except ValueError:
                pass
        if numbers:
            values.append(max(numbers) / 2**20)
    return round(statistics.median(values), 1)


def step(devices: list[SpikeDevice], baseline: float, name: str, action: str | None, settle: float = 6) -> dict:
    for device in devices:
        if action:
            device.shell(action)
    time.sleep(settle)
    used = adapter_mb()
    result = {"step": name, "adapter_mb": used, "per_device_mb": round((used - baseline) / len(devices), 1)}
    print(json.dumps(result), flush=True)
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--crosvm", required=True)
    parser.add_argument("--devices", type=int, default=1)
    parser.add_argument("--tag", default="")
    args = parser.parse_args()
    REPORTS.mkdir(parents=True, exist_ok=True)
    report: dict = {"date": date.today().isoformat(), "devices": args.devices, "steps": []}
    report["baseline_mb"] = baseline = adapter_mb()
    devices = [SpikeDevice(adb_port=6564 + index, name=f"a9-vram-{index}", crosvm=args.crosvm, graphics="gpu")
               for index in range(args.devices)]
    try:
        for device in devices:
            device.start(boot_timeout=600)
            device.shell("svc power stayon true; settings put system screen_off_timeout 1800000; "
                         "locksettings set-disabled true; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        report["boot_s"] = [device.boot_seconds for device in devices]
        time.sleep(30)
        steps = report["steps"]
        steps.append(step(devices, baseline, "home", "input keyevent HOME"))
        steps.append(step(devices, baseline, "settings", "am start -W -a android.settings.SETTINGS"))
        steps.append(step(devices, baseline, "shade", "cmd statusbar expand-notifications"))
        steps.append(step(devices, baseline, "shade closed", "cmd statusbar collapse"))
        for app in APPS[1:]:
            steps.append(step(devices, baseline, app, f"monkey -p {app} -c android.intent.category.LAUNCHER 1"))
        steps.append(step(devices, baseline, "home again", "input keyevent HOME"))
        steps.append(step(devices, baseline, "apps stopped", "; ".join(f"am force-stop {app}" for app in APPS), 8))
        for cycle in range(3):
            steps.append(step(devices, baseline, f"settings cycle {cycle + 1}",
                              "am start -W -a android.settings.SETTINGS; sleep 3; input keyevent HOME; sleep 1; "
                              "am force-stop com.android.settings"))
    except BaseException as error:
        report["error"] = repr(error)
        raise
    finally:
        out = REPORTS / f"a9-vram-{report['date']}{'-' + args.tag if args.tag else ''}.json"
        for device in devices:
            device.stop()
        time.sleep(5)
        report["after_stop_mb"] = adapter_mb()
        out.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        print(json.dumps({"baseline_mb": baseline, "after_stop_mb": report["after_stop_mb"]}), flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
