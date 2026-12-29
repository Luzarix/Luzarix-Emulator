# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Spike measurement: ARM64 translation by Digitalis in the guest (WU-A1-07).

Boots with the payload disk (raw tar: Digitalis android17 bundle + translation-bench for x86_64 and arm64),
extracts it as root, runs the bench natively and through berberis_program_runner_arm64.
Usage: python digitalis_session.py
"""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

import measure_session as m

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

ROOT = "/data/local/tmp/luz"
BUNDLE = f"{ROOT}/digitalis-prebuilts/system"


def parse(output):
    values = {}
    for line in (output or "").splitlines():
        parts = line.strip().split()
        if len(parts) == 2:
            values[parts[0]] = parts[1]
    return values


def main():
    m.COMMANDS.write_text("")
    m.SERIAL.unlink(missing_ok=True)
    env = dict(os.environ, EXTRA_BLOCK=str(dev_path("spike", "cf-16968706", "payload.img")))
    run = subprocess.Popen([m.BASH, str(m.SPIKE / "run2.sh"), "420", "pci0000:00/0000:00:01.0"], env=env)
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
    result = {"extract": m.guest(f"su 0 sh -c 'mkdir -p {ROOT} && cd {ROOT} && tar -xf /dev/block/vdb && "
                                 f"chmod -R 755 {ROOT} && ls {ROOT}'", "extract", timeout=60)}
    result["native"] = parse(m.guest(f"{ROOT}/bench/x86_64", "native", timeout=120))
    runner = f"LD_LIBRARY_PATH={BUNDLE}/lib64 {BUNDLE}/bin/berberis_program_runner_arm64"
    raw = m.guest(f"su 0 sh -c '{runner} {ROOT}/bench/arm64 2>&1'", "translated", timeout=600)
    result["translated_raw"] = (raw or "")[-1500:]
    result["translated"] = parse(raw)
    native, translated = result["native"], result["translated"]
    result["slowdown"] = {key: round(float(translated[key]) / float(native[key]), 2)
                          for key in native if key.endswith("_ms") and key in translated}
    run.terminate()
    return result


if __name__ == "__main__":
    print(json.dumps(main(), indent=2))
