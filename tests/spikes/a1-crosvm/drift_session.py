# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Spike measurement: guest clock offset against the host every <step> seconds for <minutes>.

Usage: python drift_session.py <minutes> <step seconds>
"""
import json
import subprocess
import sys
import time

import measure_session as m


def main(minutes, step):
    m.COMMANDS.write_text("")
    m.SERIAL.unlink(missing_ok=True)
    run = subprocess.Popen([m.BASH, str(m.SPIKE / "run2.sh"), str(minutes * 60 + 120), "pci0000:00/0000:00:01.0"])
    start = time.time()
    while "processing action (sys.boot_completed=1)" not in m.serial_text():
        if time.time() - start > 240:
            run.wait()
            return {"error": "no boot"}
        time.sleep(0.5)
    for attempt in range(60):
        if m.guest("echo shell-ready", f"ready{attempt}", timeout=3) is not None:
            break
    m.guest("su 0 dmesg -n 1", "quiet")
    samples = []
    first = time.time()
    index = 0
    while time.time() - first < minutes * 60:
        offset = m.clock_offset(f"clock{index}")
        samples.append({"t_s": round(time.time() - first), "offset_ms": None if offset is None else round(offset * 1000, 2)})
        index += 1
        time.sleep(step)
    valid = [s for s in samples if s["offset_ms"] is not None]
    drift = valid[-1]["offset_ms"] - valid[0]["offset_ms"] if len(valid) > 1 else None
    hours = (valid[-1]["t_s"] - valid[0]["t_s"]) / 3600 if len(valid) > 1 else None
    run.wait()
    return {"samples": samples, "drift_ms": drift, "hours": hours,
            "drift_ms_per_day": round(drift / hours * 24, 1) if drift is not None and hours else None}


if __name__ == "__main__":
    print(json.dumps(main(int(sys.argv[1]), int(sys.argv[2])), indent=2))
