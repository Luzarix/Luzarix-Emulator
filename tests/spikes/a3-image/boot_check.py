# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""WU-A3-03: does a pipeline image boot and carry its overlay?

Boots IMAGE_DIR on `luzvm`, checks the native bridge props and init, the binfmt_misc registration,
runs the arm64 bench directly (binfmt_misc → Digitalis) and through the app process path, and
prints a JSON report.
Usage: python boot_check.py IMAGE_DIR [PAYLOAD_TAR]
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

PAYLOAD = dev_path("spike", "cf-16968706", "payload.img")


def main():
    image_dir = sys.argv[1]
    payload = Path(sys.argv[2]) if len(sys.argv) > 2 else PAYLOAD
    report = {"image": image_dir}
    device = SpikeDevice(image_dir, adb_port=6560, name="a3-boot")
    try:
        device.start()
        report["boot_s"] = device.boot_seconds
        report["props"] = {name: device.shell(f"getprop {name}") for name in (
            "ro.build.fingerprint", "ro.dalvik.vm.native.bridge", "ro.dalvik.vm.isa.arm64",
            "ro.enable.native.bridge.exec", "ro.product.cpu.abilist", "ro.boot.verifiedbootstate")}
        report["verity"] = device.shell("su 0 sh -c 'ls /dev/block/mapper; dmctl list devices 2>/dev/null'")[:600]
        report["binfmt"] = device.shell("ls /proc/sys/fs/binfmt_misc/")
        report["zygote_bridge"] = device.shell("logcat -d -b all | grep -i -E 'native.?bridge|berberis' | head -8")
        device.adb("push", str(payload), "/data/local/tmp/payload.tar")
        report["extract"] = device.shell("su 0 sh -c 'mkdir -p /data/local/tmp/luz && cd /data/local/tmp/luz && "
                                         "tar -xf /data/local/tmp/payload.tar bench && chmod -R 755 bench && ls bench'")
        report["arm64_direct"] = device.shell("/data/local/tmp/luz/bench/arm64 2>&1 | head -4")
        report["file_labels"] = device.shell("ls -Z /system/lib64/libberberis_arm64.so /system/bin/arm64/linker64 "
                                             "/system/etc/ld.config.arm64.txt")
        report["selinux_denials"] = device.shell("logcat -d -b all | grep -c 'avc:  denied'")
        report["services"] = {name: device.shell(f"getprop init.svc.{name}") or "(not defined)" for name in (
            "vendor.ril-daemon", "bt_hci", "vendor.threadnetwork_hal", "vendor.uwb_hal")}
        time.sleep(60)
        exits = device.shell(r"""logcat -d -b all | grep -E "init +: Service '[^']+' .*exited" """
                             r"""| sed -E "s/.*Service '([^']+)'.*/\1/" | sort | uniq -c | sort -rn | head -8""")
        report["service_exits"] = exits.splitlines()
        report["guest_top"] = device.shell("top -b -n 1 -m 6 | tail -8").splitlines()
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, ensure_ascii=False))
