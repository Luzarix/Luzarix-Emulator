# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""WU-A3-03 probe: how the Digitalis binfmt_misc runner treats argv.

Runs the arm64 bench by absolute path, by relative path, through PATH, and calls the runner directly
with the argv layouts binfmt_misc produces, to see which ones resolve the program.
Usage: python binfmt_probe.py IMAGE_DIR
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

PAYLOAD = dev_path("spike", "cf-16968706", "payload.img")
RUNNER = "/system/bin/berberis_program_runner_binfmt_misc_arm64"
BENCH = "/data/local/tmp/luz/bench"


def main():
    report = {}
    device = SpikeDevice(sys.argv[1], adb_port=6590, name="a3-binfmt")
    try:
        device.start()
        device.adb("push", str(PAYLOAD), "/data/local/tmp/payload.tar")
        device.shell("su 0 sh -c 'mkdir -p /data/local/tmp/luz && cd /data/local/tmp/luz && tar -xf "
                     "/data/local/tmp/payload.tar bench && chmod -R 755 bench'")
        device.shell(f"su 0 sh -c 'cp {BENCH}/arm64 {BENCH}/probe64 && chmod 755 {BENCH}/probe64'")
        cases = {
            "absolute": f"{BENCH}/probe64 2>&1 | head -2",
            "relative": f"cd {BENCH} && ./probe64 2>&1 | head -2",
            "path_lookup": f"PATH={BENCH}:$PATH probe64 2>&1 | head -2",
            "runner_path_path": f"{RUNNER} {BENCH}/probe64 {BENCH}/probe64 2>&1 | head -2",
            "runner_path_name": f"{RUNNER} {BENCH}/probe64 probe64 2>&1 | head -2",
            "runner_path_only": f"{RUNNER} {BENCH}/probe64 2>&1 | head -2",
        }
        report = {name: device.shell(command) for name, command in cases.items()}
        report["binfmt_entry"] = device.shell("su 0 cat /proc/sys/fs/binfmt_misc/arm64_exe")
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, ensure_ascii=False))
