# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A6: a cloned device keeps the source's apps and data but is a phone of its own.

Boots a source device on a mobile network, leaves a file in its storage, records what identifies
it (Android ID, serial, IMSI, IMEI, Wi-Fi name, battery cell, place); stops it; clones its folder
(`luzvm clone`); boots the clone and reports the same, plus whether the file came along.
JSON report.
Usage: python clone_check.py IMAGE_DIR
"""

import json
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[0]))
from spike_device import CLONE, LOCAL, REPO, RUNTIME_LOG, SpikeDevice  # noqa: E402

NETWORK = {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}}


def identity(device: SpikeDevice) -> dict:
    net = json.loads((device.dir / "network.json").read_text(encoding="utf-8"))
    battery = json.loads((device.dir / "battery.json").read_text(encoding="utf-8"))
    location = json.loads((device.dir / "location.json").read_text(encoding="utf-8"))
    return {"android_id": device.shell("settings get secure android_id"),
            "serial": device.shell("getprop ro.serialno"),
            "imsi": net.get("subscriber", {}).get("imsi"), "imei": net.get("subscriber", {}).get("imei"),
            "operator": net.get("subscriber", {}).get("numeric") if False else
            (net.get("subscriber", {}).get("mcc", "") + net.get("subscriber", {}).get("mnc", "")),
            "ssid": net.get("ssid"), "battery_cell_mah": battery.get("full_mah"),
            "place": [round(location["latitude"], 4), round(location["longitude"], 4)],
            "proof_file": device.shell("cat /sdcard/Download/clone-proof.txt 2>&1")}


def main(image_dir: str) -> dict:
    report = {}
    source = SpikeDevice(image_dir, adb_port=6830, name="a6-clone-source", keep_disks=True, network=NETWORK)
    clone_dir = None
    try:
        source.start()
        time.sleep(20)
        source.shell("echo made-on-the-source > /sdcard/Download/clone-proof.txt")
        report["source"] = identity(source)
    finally:
        source.stop()
    try:
        target = SpikeDevice(image_dir, adb_port=6831, name="a6-clone-target", network=NETWORK)
        clone_dir = target.dir
        started = time.time()
        result = subprocess.run([*CLONE, str(source.dir), str(target.dir)],
                                cwd=str(REPO / "host" / "runtime"), capture_output=True, text=True, timeout=1800)
        report["clone"] = {"seconds": round(time.time() - started, 1), "output": result.stdout.strip(),
                           "error": result.stderr.strip()[-500:]}
        target.start()
        time.sleep(20)
        report["target"] = identity(target)
        report["marker_left"] = (target.dir / "identity-reset").exists()
        report["runtime_log"] = [l for l in (target.dir / RUNTIME_LOG).read_text(encoding="utf-8").splitlines()
                               if "identity" in l]
        target.stop()
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        for disk in list(source.dir.glob("*.img")) + (list(clone_dir.glob("*.img")) if clone_dir else []):
            try:
                disk.unlink()
            except OSError:
                pass
    same = {k: report.get("source", {}).get(k) == report.get("target", {}).get(k) for k in report.get("source", {})}
    report["same_as_source"] = same
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=2, ensure_ascii=False))
