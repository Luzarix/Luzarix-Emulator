# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A6: the fast UI tree (`luzarix-ui`) against `uiautomator dump`.

Boots IMAGE_DIR, pushes AGENT (luzarix-agentd, musl) and JAR (luzarix-ui.jar) to /data/local/tmp unless
the image has them, and on the launcher and the Settings screen measures over adb shell:
`uiautomator dump /dev/tty` (a new VM and an idle wait per call) and `luzarix-agentd ui dump` (the first
call starts the server, the next ones reuse its connection); compares the nodes (class, resource-id,
text, bounds) of both dumps and checks `since` answers UNCHANGED for a still screen. JSON report.
Usage: python ui_tree_check.py IMAGE_DIR [AGENT JAR]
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

NODE = re.compile(r'<node [^>]*?class="([^"]*)"[^>]*?>|<node [^>]*/>')
ATTRS = ("class", "resource-id", "text", "bounds")


def adb(device: SpikeDevice, *args: str, timeout: float = 120) -> subprocess.CompletedProcess:
    return subprocess.run(["adb", "-P", "5137", "-s", device.serial, *args], capture_output=True, timeout=timeout)


def timed_shell(device: SpikeDevice, command: str) -> tuple:
    started = time.perf_counter()
    out = adb(device, "exec-out", command).stdout.decode("utf-8", "replace")
    return round((time.perf_counter() - started) * 1000), out


def nodes(xml: str) -> list:
    found = []
    for tag in re.findall(r"<node [^>]*>", xml):
        attrs = dict(re.findall(r'([\w-]+)="([^"]*)"', tag))
        found.append(tuple(attrs.get(a, "") for a in ATTRS))
    return found


def screen(device: SpikeDevice, prefix: str, label: str) -> dict:
    result = {}
    times, out = [], ""
    for _ in range(3):
        ms, out = timed_shell(device, "uiautomator dump /dev/tty")
        times.append(ms)
    reference = out[:out.rfind("</hierarchy>") + len("</hierarchy>")] if "</hierarchy>" in out else out
    result["uiautomator_ms"] = times
    ours = []
    xml = ""
    for _ in range(5):
        ms, xml = timed_shell(device, f"{prefix} ui dump")
        ours.append(ms)
    result["luzarix_ui_ms"] = ours
    a, b = nodes(reference), nodes(xml)
    result["identical_xml"] = reference == xml
    result["nodes"] = {"uiautomator": len(a), "luzarix_ui": len(b), "same": a == b,
                       "only_uiautomator": [n for n in a if n not in b][:3],
                       "only_luzarix_ui": [n for n in b if n not in a][:3]}
    result["bytes"] = {"uiautomator": len(reference), "luzarix_ui": len(xml)}
    (dev_path("scratch") / f"ui-{label}-luzarix.xml").write_text(xml, encoding="utf-8")
    (dev_path("scratch") / f"ui-{label}-uiautomator.xml").write_text(reference, encoding="utf-8")
    return result


def main(image_dir: str, agent: str = "", jar: str = "") -> dict:
    report = {}
    device = SpikeDevice(image_dir, adb_port=6950, name="a6-ui")
    try:
        device.start()
        time.sleep(20)
        has_jar = "luzarix-ui.jar" in device.shell("ls /product/framework/")
        prefix = "/product/bin/luzarix-agentd"
        if agent and jar and not has_jar:
            adb(device, "push", agent, "/data/local/tmp/luzarix-agentd")
            adb(device, "push", jar, "/data/local/tmp/luzarix-ui.jar")
            device.shell("chmod 755 /data/local/tmp/luzarix-agentd")
            prefix = "LUZARIX_UI_JAR=/data/local/tmp/luzarix-ui.jar /data/local/tmp/luzarix-agentd"
        report["from_image"] = has_jar
        device.shell("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; input keyevent KEYCODE_HOME")
        time.sleep(3)
        # uiautomator first on each screen: while luzarix-ui holds UiAutomation, uiautomator cannot connect.
        report["launcher"] = screen(device, prefix, "launcher")
        device.shell("pkill -f luzarix.ui.UiServer; am start -W -n com.android.settings/.Settings")
        time.sleep(6)
        report["settings"] = screen(device, prefix, "settings")
        gen = device.shell(f"{prefix} ui ping").strip()
        number = int(gen.split("gen=")[1]) if "gen=" in gen else -1
        ms, unchanged = timed_shell(device, f"{prefix} ui dump --since {number}")
        report["still_screen"] = {"ping": gen, "since_answer_bytes": len(unchanged), "ms": ms}
        report["server"] = device.shell("ps -A -o USER,PID,NAME | grep -i app_process || ps -A | grep -i luzarix.ui")
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(*sys.argv[1:4]), indent=2, ensure_ascii=False))
