# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5: calls and SMS on the mobile network.

Boots IMAGE_DIR on a mobile network and drives the modem from the host as the engine does
(LVMP `modem.sms.deliver`, `modem.call`), and the phone side through ADB: incoming SMS reach the
phone's messages, the phone sends one (through the SMS service, as an app does; the AOSP Messaging app
does not take itself for the default SMS app on Android 17), an incoming call rings and is answered,
the caller hangs up; a dialled call rings and is answered by the other side; the phone hangs up. JSON
report, screenshots in the device folder.
Usage: python telephony_check.py IMAGE_DIR
"""

import json
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import RUNTIME_LOG, SpikeDevice  # noqa: E402

NETWORK = {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}}


def call_state(device: SpikeDevice) -> str:
    return device.shell("dumpsys telephony.registry | grep -m1 -oE 'mCallState=[0-9]'")


def screenshot(device: SpikeDevice, name: str) -> str:
    png = subprocess.run(["adb", "-P", "5137", "-s", device.serial, "exec-out", "screencap", "-p"],
                         capture_output=True, timeout=60).stdout
    path = device.dir / f"{name}.png"
    if png.startswith(b"\x89PNG"):
        path.write_bytes(png)
    return str(path)


def main(image_dir: str) -> dict:
    report = {}
    device = SpikeDevice(image_dir, adb_port=6660, name="a5-telephony", network=NETWORK)
    try:
        device.start()
        time.sleep(45)
        lvmp = device.client
        report["network"] = lvmp.call("net.status")
        report["sms_apps"] = device.shell("pm list packages | grep -iE 'messag|mms'").splitlines()
        device.shell("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")

        # Incoming SMS: a number with Cyrillic text, a name with a long Latin text.
        lvmp.call("modem.sms.deliver", {"sender": "+79001234567", "text": "Код подтверждения: 4821"})
        lvmp.call("modem.sms.deliver", {"sender": "Luzarix", "text": "Long message " + "0123456789 " * 20})
        time.sleep(12)
        report["sms_radio_log"] = device.shell(
            "logcat -d -b radio | grep -iE 'newSms|InboundSmsHandler.*(Received|processMessagePart|dispatch)' | tail -6"
        ).splitlines()
        report["sms_inbox"] = device.shell(
            "content query --uri content://sms/inbox --projection address:body").splitlines()[:4]
        report["sms_screenshot"] = screenshot(device, "sms")

        # Outgoing SMS: ISms transaction 6 of Android 17 (sendTextForSubscriberWithOptions), shell caller.
        device.shell("service call isms 6 i32 1 s16 com.android.shell i32 -1 s16 +79161234567 i32 -1 "
                     "s16 'Hello from Luzarix' i32 0 i32 0 i32 1 i64 0 i32 0")
        time.sleep(5)
        report["sms_sent_box"] = device.shell("content query --uri content://sms/sent --projection address:body"
                                              ).splitlines()[:2]

        # Incoming call: rings, the phone answers, the caller hangs up.
        lvmp.call("modem.call", {"operation": "incoming", "number": "+79001112233"})
        time.sleep(5)
        report["incoming_ringing"] = call_state(device)
        report["incoming_screenshot"] = screenshot(device, "incoming-call")
        device.shell("input keyevent KEYCODE_CALL")
        time.sleep(4)
        report["incoming_answered"] = call_state(device)
        lvmp.call("modem.call", {"operation": "end", "number": "+79001112233"})
        time.sleep(4)
        report["incoming_ended"] = call_state(device)

        # Dialled call: rings at the other side, answered after a few seconds; the phone hangs up.
        device.shell("am start -a android.intent.action.CALL -d tel:+79161234567")
        time.sleep(3)
        report["dial_state"] = call_state(device)
        time.sleep(10)
        report["dial_screenshot"] = screenshot(device, "dialled-call")
        device.shell("input keyevent KEYCODE_ENDCALL")
        time.sleep(4)
        report["dial_ended"] = call_state(device)

        modem_log = (device.dir / "modem.log").read_text(encoding="utf-8").splitlines()
        report["modem_calls"] = [l for l in modem_log if any(k in l for k in ("ATD", "ATA", "ATH", "CHLD", "RING",
                                                                               "CLCC: "))][:16]
        report["modem_sms"] = [l for l in modem_log if any(k in l for k in ("CMT", "CNMA", "CMGS", " sms "))][:10]
        report["runtime_log"] = [l for l in (device.dir / RUNTIME_LOG).read_text(encoding="utf-8").splitlines()
                               if "modem: call" in l or "modem: sms" in l]
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1]), indent=2, ensure_ascii=False))
