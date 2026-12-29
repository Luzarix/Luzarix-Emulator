# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""WU-A3-03: an arm64-only APK on the x86_64 image through Digitalis.

Installs APK (Termux 0.118.3 arm64-v8a, SHA-256 checked by the caller), checks the ABI the package
manager chose, starts the app (its JNI library and bootstrap are arm64: they load through the native
bridge), runs an arm64 program of the bootstrap as the app, takes a screenshot. Prints a JSON report.
Usage: python apk_check.py IMAGE_DIR APK
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

PACKAGE = "com.termux"


def main():
    image_dir, apk = sys.argv[1], sys.argv[2]
    report = {"image": image_dir, "apk": Path(apk).name}
    device = SpikeDevice(image_dir, adb_port=6580, name="a3-apk")
    try:
        device.start()
        report["boot_s"] = device.boot_seconds
        report["install"] = device.adb("install", "-r", apk, timeout=300).splitlines()[-1:]
        report["abi"] = device.shell(f"pm dump {PACKAGE} | grep -m2 -E 'primaryCpuAbi|secondaryCpuAbi'")
        device.shell("wm dismiss-keyguard")
        time.sleep(2)
        report["start"] = device.shell(f"am start -W -n {PACKAGE}/.app.TermuxActivity").splitlines()[-3:]
        started = time.time()
        while time.time() - started < 240:   # bootstrap extraction (arm64 JNI library) on first start
            if "bash" in device.shell(f"run-as {PACKAGE} ls files/usr/bin 2>/dev/null | grep -x bash"):
                break
            time.sleep(5)
        report["bootstrap_s"] = round(time.time() - started)
        pid = device.shell(f"pidof {PACKAGE}")
        report["pid"] = pid
        report["bridge_in_process"] = device.shell(
            f"su 0 sh -c 'grep -m3 -oE \"libberberis_arm64.so|/arm64/libc.so|libtermux.so\" /proc/{pid}/maps | sort -u'")
        report["bootstrap"] = device.shell(f"run-as {PACKAGE} ls files/usr/bin | head -5")
        report["arm64_program"] = device.shell(
            f"run-as {PACKAGE} sh -c 'cd files && ./usr/bin/uname -m; ./usr/bin/bash -c \"echo bash $BASH_VERSION\"'")
        report["file_type"] = device.shell(f"run-as {PACKAGE} sh -c 'head -c 20 files/usr/bin/bash | od -A n -t x1 | head -2'")
        report["crashes"] = device.shell(f"logcat -d -b crash | grep -c {PACKAGE}")
        shot = device.dir / "termux.png"
        report["screenshot"] = str(shot)
        import subprocess
        png = subprocess.run(["adb", "-P", "5137", "-s", device.serial, "exec-out", "screencap", "-p"],
                             capture_output=True, timeout=60).stdout
        if png.startswith(b"\x89PNG"):
            shot.write_bytes(png)
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, ensure_ascii=False))
