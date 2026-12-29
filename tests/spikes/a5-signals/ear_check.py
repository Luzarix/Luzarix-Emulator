# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5: the phone goes to the ear during a call.

Boots IMAGE_DIR on a mobile network with the `hand` motion model, rings the phone from the host
(LVMP `modem.call`), answers on the phone and reads what Android sees: the motion state (`at_ear`),
the display's proximity state (the in-call screen turns the screen off while near) and the last
proximity / light events; then the caller hangs up and the same is read again. JSON report.
Usage: python ear_check.py IMAGE_DIR
"""

import json
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE.parents[1] / "tools" / "signal-probe"))
from spike_device import RUNTIME_LOG, SpikeDevice  # noqa: E402
import build_probe as probe_build  # noqa: E402

PROBE = "CLASSPATH=/data/local/tmp/signal-probe.dex app_process /system/bin luzarix.probe.SignalProbe"

NETWORK = {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}}
NUMBER = "+79001112233"


def snapshot(device: SpikeDevice) -> dict:
    return {
        "motion": {k: v for k, v in device.client.call("sensor.model.status").items()
                   if k in ("active", "at_ear", "gravity")},
        "display": device.shell("dumpsys display | grep -iE 'mProximitySensorEnabled|ScreenOffBecauseOfProximity' "
                                "| head -2").splitlines(),
        "wakefulness": device.shell("dumpsys power 2>/dev/null | grep -m1 mWakefulness="),
        "proximity_events": device.shell("dumpsys sensorservice | grep -iA4 'proximity.*last' | head -5"
                                         ).splitlines(),
        "proximity_wake_lock": device.shell("dumpsys power 2>/dev/null | grep -i 'PROXIMITY_SCREEN_OFF' | head -2"
                                            ).splitlines(),
        "audio_route": device.shell("dumpsys telecom | grep -iE 'audio route|route=|CallAudioRoute' | tail -3"
                                    ).splitlines(),
        "app_sees": app_sees(device),
    }


def app_sees(device: SpikeDevice) -> dict:
    """Proximity (type 8) and light (type 5) as an app's listener reads them for 3 s."""
    text = device.shell(f"{PROBE} sensors 3 20000", timeout=120)
    start = text.find("[")
    rows = json.loads(text[start:]) if start >= 0 else []
    return {{8: "proximity", 5: "light"}[row["type"]]: {k: row[k] for k in ("events", "mean")}
            for row in rows if row["type"] in (8, 5)}


def main(image_dir: str) -> dict:
    report = {}
    dex = probe_build.build(dev_path("scratch", "signal-probe"))
    device = SpikeDevice(image_dir, adb_port=6930, name="a5-ear", network=NETWORK)
    try:
        device.start()
        subprocess.run(["adb", "-P", "5137", "-s", device.serial, "push", str(dex), "/data/local/tmp/"],
                       capture_output=True, timeout=60)
        time.sleep(30)
        lvmp = device.client
        lvmp.call("sensor.model.set", {"model": "hand"})
        device.shell("settings put system screen_off_timeout 1800000; input keyevent KEYCODE_WAKEUP; sleep 1; "
                     "wm dismiss-keyguard")
        report["before"] = snapshot(device)
        lvmp.call("modem.call", {"operation": "incoming", "number": NUMBER})
        time.sleep(5)
        report["ringing"] = snapshot(device)
        device.shell("input keyevent KEYCODE_CALL")
        time.sleep(6)
        report["in_call"] = snapshot(device)
        lvmp.call("modem.call", {"operation": "end", "number": NUMBER})
        time.sleep(5)
        report["after"] = snapshot(device)
        report["runtime_log"] = [json.loads(l)["msg"] for l in (device.dir / RUNTIME_LOG).read_text(
            encoding="utf-8").splitlines() if "ear" in l or "modem: call" in l]
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=2, ensure_ascii=False))
