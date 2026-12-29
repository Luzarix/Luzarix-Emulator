# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Spike: host input without ADB — touches and keys through virtio-input pipes (crosvm patch 0002).

Checks that the guest sees a hardware touchscreen and keyboard, and that the events arrive with
the expected codes, from the hardware device (getevent) and in InputReader (dumpsys input).
Usage: python input_session.py
"""
import json
import subprocess
import time

import measure_session as m

INPUT = m.SPIKE / "input.in"


def send(line, wait=2.0):
    with INPUT.open("a", encoding="utf-8") as f:
        f.write(line + "\n")
    time.sleep(wait)


def main():
    m.COMMANDS.write_text("")
    m.SERIAL.unlink(missing_ok=True)
    run = subprocess.Popen([m.BASH, str(m.SPIKE / "run3.sh"), "300", "pci0000:00/0000:00:01.0"])
    start = time.time()
    while "processing action (sys.boot_completed=1)" not in m.serial_text():
        if time.time() - start > 240:
            run.wait()
            return {"error": "no boot"}
        time.sleep(0.5)
    for attempt in range(60):
        if m.guest("echo shell-ready", f"ready{attempt}", timeout=3) is not None:
            break
    m.guest("su 0 dmesg -n 1", "quiet")
    result = {"boot_completed_s": round(time.time() - start, 1)}
    result["devices"] = m.guest("getevent -i 2>/dev/null | grep -E 'add device|name:|bus:' ", "devices", timeout=20)
    m.guest("su 0 sh -c 'getevent -lt > /data/local/tmp/ev.txt 2>&1 &'", "record")
    time.sleep(1)
    send("tap 360 640")
    send("swipe 360 1000 360 400 300")
    send("text hello")
    send("key HOME")
    result["events"] = m.guest("su 0 sh -c 'pkill getevent; grep -cE \"ABS_MT_POSITION|EV_KEY\" /data/local/tmp/ev.txt;"
                               " grep -E \"BTN_TOUCH|KEY_H |KEY_HOME\" /data/local/tmp/ev.txt | head -8'", "events")
    result["input_dumpsys"] = m.guest("dumpsys input | grep -A4 -E 'Luzarix Touchscreen|Virtio Keyboard' | head -30",
                                      "dumpsys", timeout=30)
    run.terminate()
    return result


if __name__ == "__main__":
    print(json.dumps(main(), indent=2))
