# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5: sensor motion models as an app sees them.

Boots IMAGE_DIR, pushes `tests/tools/signal-probe` (built on the fly) and, under each motion model
(LVMP `sensor.model.set`), listens to the sensors like an app at 50 Hz: rate, mean, spread, distinct
samples of the hardware sensors and of Android's fused ones; plus the battery as BatteryManager
reports it. JSON report.
Usage: python motion_check.py IMAGE_DIR
"""

import json
import math
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[0]))
sys.path.insert(0, str(HERE.parents[1] / "tools" / "signal-probe"))
from spike_device import SpikeDevice  # noqa: E402
import build_probe as probe_build  # noqa: E402

PROBE = "CLASSPATH=/data/local/tmp/signal-probe.dex app_process /system/bin luzarix.probe.SignalProbe"
KEEP = {1: "accelerometer", 4: "gyroscope", 2: "magnetometer", 9: "gravity", 10: "linear_acceleration",
        11: "rotation_vector", 5: "light", 6: "pressure"}


def probe(device: SpikeDevice, seconds: int = 4) -> dict:
    text = device.shell(f"{PROBE} sensors {seconds} 20000", timeout=120)
    start = text.find("[")
    rows = json.loads(text[start:]) if start >= 0 else []
    result = {}
    for row in rows:
        if row["type"] in KEEP:
            name = KEEP[row["type"]]
            result[name] = {k: row[k] for k in ("events", "rate_hz", "distinct", "mean", "std")}
            if name == "accelerometer" and len(row["mean"]) == 3:
                x, y, z = row["mean"]
                result[name]["pitch_deg"] = round(math.degrees(math.atan2(y, z)), 1)
                result[name]["norm"] = round(math.sqrt(x * x + y * y + z * z), 2)
    result["listed"] = sorted(f"{row['name']} ({row['vendor']})" for row in rows)
    return result


def main(image_dir: str) -> dict:
    report = {}
    dex = probe_build.build(dev_path("scratch", "signal-probe"))
    device = SpikeDevice(image_dir, adb_port=6720, name="a5-motion")
    try:
        device.start()
        lvmp = device.client
        subprocess.run(["adb", "-P", "5137", "-s", device.serial, "push", str(dex), "/data/local/tmp/"],
                       capture_output=True, timeout=60)
        time.sleep(5)
        report["status"] = lvmp.call("sensor.model.status")
        report["auto"] = probe(device)
        for model in ("table", "walk", "drive"):
            report[f"set_{model}"] = lvmp.call("sensor.model.set", {"model": model})
            time.sleep(3)
            report[model] = probe(device)
            report[model].pop("listed", None)
        raw = device.shell(f"{PROBE} battery", timeout=60)
        try:
            report["battery"] = json.loads(raw.strip().splitlines()[-1])
        except (ValueError, IndexError):
            report["battery_raw"] = raw.splitlines()[-12:]
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=2, ensure_ascii=False))
