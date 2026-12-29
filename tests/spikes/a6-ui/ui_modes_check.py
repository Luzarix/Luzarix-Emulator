# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A6: luzarix-ui from the image, every path and mode, against `uiautomator dump`.

Boots IMAGE_DIR, opens Settings and the volume panel (a SystemUI window `uiautomator dump` does not
read), and measures: LVMP `agent.ui.tree` (the agent starts the server as root; active, `windows`,
`all`, `since`), adb shell `luzarix-agentd ui dump [--windows|--all]` against that server, and
`uiautomator dump /dev/tty`. Node counts, view-only nodes, packages; XML in
<dev root>/scratch/ui-layers/. Usage: python ui_modes_check.py IMAGE_DIR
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


def summary(xml: str) -> dict:
    return {"nodes": xml.count("<node "), "view_only": xml.count('source="views"'),
            "packages": sorted(set(re.findall(r'package="([^"]+)"', xml)))}


def main(image_dir: str) -> dict:
    OUT.mkdir(parents=True, exist_ok=True)
    report = {}
    device = SpikeDevice(image_dir, adb_port=7020, name="a6-ui-modes")

    def adb(command: str) -> tuple:
        started = time.perf_counter()
        out = subprocess.run(["adb", "-P", "5137", "-s", device.serial, "exec-out", command],
                             capture_output=True, timeout=120).stdout.decode("utf-8", "replace")
        return round((time.perf_counter() - started) * 1000), out

    def lvmp(label: str, **params) -> dict:
        started = time.perf_counter()
        result = device.client.call("agent.ui.tree", params, timeout=60)
        wall = round((time.perf_counter() - started) * 1000)
        if result["xml"]:
            (OUT / f"modes-{label}.xml").write_text(result["xml"], encoding="utf-8")
        return {"wall_ms": wall, "guest_ms": result["ms"], "changed": result["changed"],
                "generation": result["generation"], **summary(result["xml"])}

    try:
        device.start()
        time.sleep(20)
        device.shell("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; am start -W -n com.android.settings/.Settings")
        time.sleep(4)
        device.shell("input keyevent KEYCODE_VOLUME_UP")
        time.sleep(1)
        report["lvmp_first"] = lvmp("first")
        report["lvmp_active"] = [lvmp("active")["wall_ms"] for _ in range(5)]
        report["lvmp_windows"] = lvmp("windows", windows=True)
        report["lvmp_all"] = lvmp("all", all=True)
        report["lvmp_all_again"] = lvmp("all", all=True)["wall_ms"]
        report["lvmp_since"] = lvmp("since", all=True, since=report["lvmp_all"]["generation"])
        device.shell("input keyevent KEYCODE_VOLUME_UP")
        for label, args in (("adb_active", ""), ("adb_windows", " --windows"), ("adb_all", " --all")):
            ms, out = adb("/product/bin/luzarix-agentd ui dump" + args)
            report[label] = {"wall_ms": ms, **summary(out)}
        device.shell("su 0 pkill -f luzarix.ui.UiServer; input keyevent KEYCODE_VOLUME_UP")
        time.sleep(1)
        ms, out = adb("uiautomator dump /dev/tty")
        out = out[:out.rfind("</hierarchy>") + 12]
        (OUT / "modes-uiautomator.xml").write_text(out, encoding="utf-8")
        report["uiautomator"] = {"wall_ms": ms, **summary(out)}
        report["agent_connected"] = device.client.call("agent.health", {})["connected"]
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=1, ensure_ascii=False))
