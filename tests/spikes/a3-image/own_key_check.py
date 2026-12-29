# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A3: an image signed with Luzarix's own AVB key boots, and Android's verified boot accepts the chain
(reference PC).

Boots each IMAGE_DIR given, then reads: boot time, what first-stage init's AVB code logged (libfs_avb /
fs_mgr / dm-verity lines from the kernel log), the verified-boot properties, whether every chained part
was verified (`avb`/`vbmeta` errors), and that the board still works (agent, a UI tree). JSON report.
Usage: python own_key_check.py IMAGE_DIR [IMAGE_DIR ...]
"""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

PROPS = ("ro.boot.verifiedbootstate", "ro.boot.vbmeta.device_state", "ro.boot.veritymode", "ro.boot.avb_version",
         "ro.boot.vbmeta.hash_alg", "ro.boot.vbmeta.digest", "partition.system.verified", "partition.vendor.verified",
         "ro.build.tags")


def check(image_dir: str, port: int) -> dict:
    report = {"image": Path(image_dir).name}
    device = SpikeDevice(image_dir, adb_port=port, name="a3-own-key")
    try:
        started = time.monotonic()
        device.start()
        report["boot_s"] = round(time.monotonic() - started, 1)
        time.sleep(10)
        report["props"] = {name: device.shell(f"getprop {name}").strip() for name in PROPS}
        report["kernel_avb"] = device.shell(
            "su 0 dmesg | grep -iE 'libfs_avb|avb_|vbmeta|verity|fs_mgr.*(avb|verif)' | tail -12").splitlines()
        report["errors"] = [line for line in report["kernel_avb"]
                            if any(word in line.lower() for word in ("error", "fail", "mismatch", "invalid"))]
        report["agent"] = device.client.call("agent.health", {}).get("connected")
        tree = device.client.call("agent.ui.tree", {}, timeout=60)
        report["ui_nodes"] = tree["xml"].count("<node ")
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps([check(image, 7030 + 10 * i) for i, image in enumerate(sys.argv[1:])], indent=1,
                     ensure_ascii=False))
