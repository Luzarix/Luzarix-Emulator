# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""User-supplied Google services as a per-device layer (WU-M-04 spike): does overlayfs over /product and /system_ext
from a read-only erofs layer disk give Android working privileged GMS apps?

    python tests/spikes/m04-gms/layer_session.py LAYER_IMG [--wait 240] [--image DIR]

LAYER_IMG: an erofs image with `product/` and `system_ext/` trees (the package's files, labeled `system_file`).
Boots a device on `luzvm` with the layer as a second disk, mounts it from a root shell and restarts the framework
(`--at-boot`: the image mounts it before system_server starts) and reports: the layer's labels, the GMS packages and their flags, privapp allowlist complaints, the Play Store activity,
the GSF ID after check-in. Screenshots and the result go to the device folder (`gms_session.json`).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

PACKAGES = ("com.google.android.gms", "com.google.android.gsf", "com.android.vending")
MOUNTS = """set -e
dev=$(for d in /sys/block/vd*; do [ "$(cat $d/ro)" = 1 ] && echo /dev/block/${d##*/}; done | head -1)
echo "layer device $dev"
mkdir -p /mnt/luzarix_layer
mount -t erofs -o ro $dev /mnt/luzarix_layer
for part in product system_ext; do
  mount -t overlay overlay -o ro,lowerdir=/mnt/luzarix_layer/$part:/$part /$part
done
mount | grep -E 'luzarix_layer|overlay'
"""


def wait_for(device: SpikeDevice, command: str, pattern: str, seconds: float) -> str:
    deadline = time.time() + seconds
    output = ""
    while time.time() < deadline:
        output = device.shell(command, timeout=60)
        if re.search(pattern, output):
            return output
        time.sleep(3)
    return output


def gsf_id(device: SpikeDevice) -> str:
    out = device.shell("content query --uri content://com.google.android.gsf.gservices --projection value "
                       "--where \"name='android_id'\"", timeout=60)
    found = re.search(r"value=(\d+)", out)
    return found.group(1) if found else out[-200:]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("layer", type=Path)
    parser.add_argument("--wait", type=int, default=240, help="seconds for check-in before reading the GSF ID")
    parser.add_argument("--image")
    parser.add_argument("--at-boot", action="store_true", help="the image mounts the layer itself (luz20 and later)")
    args = parser.parse_args()
    result: dict = {"layer": str(args.layer)}
    device = SpikeDevice(image_dir=args.image, name="gms-spike")
    device.spec["layers"] = [str(args.layer.resolve())]
    with device:
        result["device_dir"] = str(device.dir)
        result["boot_s"] = device.boot_seconds
        print(device.adb("root"), flush=True)
        time.sleep(3)
        device.adb("wait-for-device", timeout=60)
        if args.at_boot:
            result["mount"] = device.shell("mount | grep -E 'luzarix/layers|overlay'; dmesg | grep -i 'layers'", timeout=60)
        else:
            script = device.dir / "mounts.sh"
            script.write_bytes(MOUNTS.encode())
            device.adb("push", str(script), "/data/local/tmp/mounts.sh", timeout=60)
            result["mount"] = device.shell("sh /data/local/tmp/mounts.sh", timeout=60)
        result["labels"] = device.shell("ls -Zd /product/priv-app/GmsCore /product/priv-app/GmsCore/GmsCore.apk "
                                        "/system_ext/priv-app/GoogleServicesFramework /product/etc/permissions/"
                                        "com.google.android.gms.xml", timeout=60)
        if not args.at_boot:
            device.shell("stop; start", timeout=60)
        started = time.time()
        packages = wait_for(device, "pm list packages -s", "com.google.android.gms", 240)
        result["framework_restart_s"] = round(time.time() - started, 1)
        result["packages"] = {name: name in packages for name in PACKAGES}
        result["flags"] = {name: re.findall(r"(?:pkgFlags|privatePkgFlags)=\[[^\]]*\]", device.shell(
            f"dumpsys package {name}", timeout=60)) for name in PACKAGES}
        result["privapp_complaints"] = device.shell(
            "logcat -d | grep -iE 'privapp|not in privapp-permissions' | head -20", timeout=60)
        wait_for(device, "service check activity", "found", 120)
        time.sleep(5 if args.at_boot else 30)           # a restarted framework settles; the display went off
        device.shell("input keyevent WAKEUP; wm dismiss-keyguard; svc power stayon true", timeout=60)
        result["wifi"] = device.shell("cmd wifi status | head -2; ip -4 addr show wlan0 | grep inet", timeout=60)
        device.shell("monkey -p com.android.vending -c android.intent.category.LAUNCHER 1", timeout=60)
        time.sleep(20)
        device.shell("screencap -p /data/local/tmp/vending.png", timeout=60)
        device.adb("pull", "/data/local/tmp/vending.png", str(device.dir / "vending.png"), timeout=60)
        result["top_activity"] = device.shell("dumpsys activity activities | grep -m1 topResumedActivity", timeout=60)
        time.sleep(args.wait)
        result["gsf_id"] = gsf_id(device)
        result["gms_crashes"] = device.shell("logcat -d -b crash | head -40", timeout=60)
        (device.dir / "gms_session.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
