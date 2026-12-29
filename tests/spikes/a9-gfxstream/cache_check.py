# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Shader and pipeline caches of a GPU device (WU-A9-06): the first use of the shade, Settings and the launcher after
a boot, on the first boot of a device and on its next boot (same disks).

    python tests/spikes/a9-gfxstream/cache_check.py --crosvm <runtime pack>/crosvm.exe [--boots 2] [--tag T]

`--wipe-last` deletes the guest's shader caches before the last boot: the last boot against the one before
shows what the caches give alone. Per boot: cold start of Settings (`am start -W` TotalTime), its first scroll, the first three shade openings and the
launcher's app list — frames, jank and p95 / p99 from `dumpsys gfxinfo`; the guest's shader cache files (EGL blob
cache of each app) and their size. Report: `<dev root>/reports/a9-cache-<date>[-tag].json`.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import sys
import time
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE))
from spike_device import SpikeDevice  # noqa: E402
from gpu_check import gfxinfo  # noqa: E402

REPORTS = dev_path("reports")
W, H = 720, 1280


def frames(device: SpikeDevice, package: str, action: str, pause: float = 1.0) -> dict:
    device.shell(f"dumpsys gfxinfo {package} reset >/dev/null")
    device.shell(action, timeout=300)
    time.sleep(pause)
    return gfxinfo(device.shell(f"dumpsys gfxinfo {package}"))


def shader_caches(device: SpikeDevice) -> dict:
    listing = device.shell("su 0 sh -c 'for f in $(find /data/user_de /data/data /data/misc -name \"*shader*cache*\" "
                           "-o -name \"*blob_cache*\" 2>/dev/null); do echo $(stat -c %s $f) $f; done'")
    files = [line.split(" ", 1) for line in listing.splitlines() if re.match(r"^\d+ /", line)]
    return {"files": len(files), "kb": sum(int(size) for size, _ in files) // 1024,
            "largest": sorted(((int(size) // 1024, path) for size, path in files), reverse=True)[:5]}


def scenario(device: SpikeDevice) -> dict:
    device.shell("input keyevent HOME")
    time.sleep(3)
    result = {}
    start = device.shell("am start -W -a android.settings.SETTINGS")
    match = re.search(r"TotalTime: (\d+)", start)
    result["settings_cold_start_ms"] = int(match.group(1)) if match else None
    swipes = (f"for i in 1 2 3 4 5; do cmd input swipe {W // 2} {H * 3 // 4} {W // 2} {H // 4} 250; sleep 0.4; done")
    result["settings_first_scroll"] = frames(device, "com.android.settings", swipes)
    device.shell("input keyevent HOME")
    time.sleep(2)
    shade = "for i in 1 2 3; do cmd statusbar expand-notifications; sleep 1; cmd statusbar collapse; sleep 1; done"
    result["shade_first_three"] = frames(device, "com.android.systemui", shade)
    apps = (f"cmd input swipe {W // 2} {H - 100} {W // 2} {H // 4} 300; sleep 1.5; "
            f"cmd input swipe {W // 2} {H // 2} {W // 2} {H - 50} 300; sleep 1")
    result["launcher_app_list"] = frames(device, "com.android.launcher3", apps)
    result["guest_caches"] = shader_caches(device)
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--crosvm", required=True)
    parser.add_argument("--boots", type=int, default=2)
    parser.add_argument("--tag", default="")
    parser.add_argument("--wipe-last", action="store_true", help="delete the guest's shader caches before the last boot")
    args = parser.parse_args()
    REPORTS.mkdir(parents=True, exist_ok=True)
    report: dict = {"date": date.today().isoformat(), "boots": []}
    device = SpikeDevice(adb_port=6566, name="a9-cache", crosvm=args.crosvm, graphics="gpu", keep_disks=True)
    try:
        for boot in range(args.boots):
            device.start(boot_timeout=600)
            device.shell("svc power stayon true; settings put system screen_off_timeout 1800000; "
                         "locksettings set-disabled true; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
            time.sleep(30)
            run = {"boot": boot + 1, "boot_s": device.boot_seconds, **scenario(device)}
            if args.wipe_last and boot == args.boots - 2:
                device.shell("su 0 sh -c 'find /data/user_de /data/data -name \"*shaders_cache*\" -delete'")
                run["caches_wiped_after"] = True
            print(json.dumps(run), flush=True)
            report["boots"].append(run)
            device.stop()
    except BaseException as error:
        report["error"] = repr(error)
        device.stop()
        raise
    finally:
        out = REPORTS / f"a9-cache-{report['date']}{'-' + args.tag if args.tag else ''}.json"
        out.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        shutil.rmtree(device.dir, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
