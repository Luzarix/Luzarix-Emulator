# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A6: what each UI source sees on one screen.

Boots IMAGE_DIR (with luzarix-ui in /product), opens Settings and reads the screen three ways:
1. LVMP `agent.ui.tree` (the agent starts luzarix-ui as root), active window and every window;
2. `luzarix-agentd ui dump` over adb shell (the shell client reaches the root server: SELinux rule);
3. WindowManager's own view hierarchies of every visible window (`cmd window dump-visible-window-views`,
   the encoded `ViewDebug` dump each app process writes), saved for `view_dump.py` to decode.
Timings, node counts; files in <dev root>/scratch/ui-layers/. Usage: python ui_layers_check.py IMAGE_DIR
"""

import json
import re
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

OUT = dev_path("scratch", "ui-layers")


def adb(device: SpikeDevice, *args: str, timeout: float = 120) -> subprocess.CompletedProcess:
    return subprocess.run(["adb", "-P", "5137", "-s", device.serial, *args], capture_output=True, timeout=timeout)


def count(xml: str) -> int:
    return len(re.findall(r"<node ", xml))


def lvmp_tree(device: SpikeDevice, **params) -> dict:
    started = time.perf_counter()
    result = device.client.call("agent.ui.tree", params, timeout=60)
    result["wall_ms"] = round((time.perf_counter() - started) * 1000)
    return result


def main(image_dir: str) -> dict:
    OUT.mkdir(parents=True, exist_ok=True)
    report = {}
    device = SpikeDevice(image_dir, adb_port=6970, name="a6-ui-layers")
    try:
        device.start()
        time.sleep(20)
        device.shell("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; am start -W -n com.android.settings/.Settings")
        time.sleep(6)
        first = lvmp_tree(device)
        report["lvmp_first"] = {k: first[k] for k in ("generation", "ms", "wall_ms")} | {"nodes": count(first["xml"])}
        again = [lvmp_tree(device) for _ in range(5)]
        report["lvmp_again_wall_ms"] = [r["wall_ms"] for r in again]
        unchanged = lvmp_tree(device, since=again[-1]["generation"])
        report["lvmp_since"] = {"changed": unchanged["changed"], "wall_ms": unchanged["wall_ms"]}
        windows = lvmp_tree(device, windows=True)
        report["lvmp_windows"] = {"nodes": count(windows["xml"]), "wall_ms": windows["wall_ms"]}
        (OUT / "settings-active.xml").write_text(first["xml"], encoding="utf-8")
        (OUT / "settings-windows.xml").write_text(windows["xml"], encoding="utf-8")

        started = time.perf_counter()
        shell = adb(device, "exec-out", "/product/bin/luzarix-agentd ui dump").stdout.decode("utf-8", "replace")
        report["adb_cli"] = {"nodes": count(shell), "wall_ms": round((time.perf_counter() - started) * 1000),
                             "same_as_lvmp": shell == first["xml"]}
        report["server_process"] = device.shell("ps -A -o USER,PID,LABEL,ARGS | grep -i luzarix.ui | grep -v grep")

        started = time.perf_counter()
        views = adb(device, "exec-out", "cmd window dump-visible-window-views", timeout=120).stdout
        report["view_dump"] = {"bytes": len(views), "wall_ms": round((time.perf_counter() - started) * 1000),
                               "zip": views[:2] == b"PK"}
        (OUT / "settings-views.zip").write_bytes(views)
        report["windows"] = device.shell("dumpsys window windows | grep -E 'Window #|mFrame=|isVisible=true' "
                                         "| head -40").splitlines()
        report["denials"] = device.shell("logcat -d | grep -i 'avc: denied' | grep -iE 'luzarix|shell' | tail -5"
                                         ).splitlines()
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=2, ensure_ascii=False))
