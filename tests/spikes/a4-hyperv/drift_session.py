# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Raw guest clock drift with and without the Hyper-V enlightenments (WU-A4-02): two devices side by side.

    python tests/spikes/a4-hyperv/drift_session.py --hours 4 [--step 120] [--out FILE]

Starts one device with LUZ_WHPX_ENLIGHTENMENTS=0 and one with the enlightenments, then every `step` seconds samples
each guest's monotonic clock (`/proc/timer_list`: never stepped by the runtime's time keeper) against the host's
wall clock (disciplined by Windows Time). The drift is the slope of a least-squares line through the offsets, in
ppm and seconds per day. The host CPU time of each device's crosvm processes over the same span compares idle cost
under identical host load. Samples and results are rewritten to the output file after every round, so a stopped
run still has its data.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from android_session import cpu_seconds, descendants  # noqa: E402
from spike_device import LOCAL, SpikeDevice  # noqa: E402

NOW = re.compile(r"now at (\d+) nsecs")


def sample(device: SpikeDevice, tries: int = 3) -> dict | None:
    """Guest monotonic minus host wall clock (seconds) from the try with the shortest round trip."""
    best = None
    for _ in range(tries):
        before = time.time()
        out = device.shell("su 0 head -n 3 /proc/timer_list", timeout=30)
        after = time.time()
        match = NOW.search(out)
        if not match:
            continue
        host = (before + after) / 2
        entry = {"host": host, "offset_s": int(match.group(1)) / 1e9 - host, "rtt_ms": round((after - before) * 1000, 1)}
        if best is None or entry["rtt_ms"] < best["rtt_ms"]:
            best = entry
    return best


def drift(samples: list[dict]) -> dict:
    if len(samples) < 3:
        return {}
    xs = [s["host"] - samples[0]["host"] for s in samples]
    ys = [s["offset_s"] - samples[0]["offset_s"] for s in samples]
    mx, my = sum(xs) / len(xs), sum(ys) / len(ys)
    slope = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sum((x - mx) ** 2 for x in xs)
    residual = max(abs(y - (my + slope * (x - mx))) for x, y in zip(xs, ys))
    return {"hours": round(xs[-1] / 3600, 2), "ppm": round(slope * 1e6, 2), "s_per_day": round(slope * 86400, 3),
            "max_residual_ms": round(residual * 1000, 1)}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--hours", type=float, default=4)
    parser.add_argument("--step", type=int, default=120)
    parser.add_argument("--settle", type=int, default=300, help="seconds after boot before measuring")
    parser.add_argument("--out", type=Path, default=Path(LOCAL["device_root"]) / "drift_session.json")
    args = parser.parse_args()

    devices: dict[str, SpikeDevice] = {}
    samples: dict[str, list[dict]] = {"off": [], "on": []}
    result: dict[str, dict] = {}
    try:
        for name, port, off in (("off", 6560, True), ("on", 6562, False)):
            if off:
                os.environ["LUZ_WHPX_ENLIGHTENMENTS"] = "0"
            else:
                os.environ.pop("LUZ_WHPX_ENLIGHTENMENTS", None)
            devices[name] = SpikeDevice(adb_port=port, name=f"drift-{name}").start()
        time.sleep(args.settle)
        pids = {name: descendants(device.process.pid) for name, device in devices.items()}
        cpu_start = {name: cpu_seconds(p) for name, p in pids.items()}
        begin = time.monotonic()
        end = time.time() + args.hours * 3600
        while time.time() < end:
            for name, device in devices.items():
                entry = sample(device)
                if entry:
                    samples[name].append(entry)
            wall = time.monotonic() - begin
            result = {name: {"drift": drift(rows), "samples": rows} for name, rows in samples.items()}
            for name, p in pids.items():
                cpu = cpu_seconds(p) - cpu_start[name]
                result[name]["idle_cpu"] = {"wall_s": round(wall), "cpu_s": round(cpu, 1),
                                            "cpu_percent_of_one_core": round(100 * cpu / wall, 2) if wall else None}
            args.out.write_text(json.dumps(result, indent=2), encoding="utf-8")
            time.sleep(args.step)
    finally:
        for device in devices.values():
            device.stop()
    print(json.dumps({name: {k: v for k, v in data.items() if k != "samples"} for name, data in result.items()},
                     indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
