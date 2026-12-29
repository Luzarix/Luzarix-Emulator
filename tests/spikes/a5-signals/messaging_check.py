# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5: the profile messaging app as the default SMS app.

Boots IMAGE_DIR on a mobile network and reports whether AOSP Messaging works as the default SMS app:
the framework's view of the default (SmsApplication), a notification for an incoming SMS, and a
message sent from its compose screen reaching the modem. With `--grant` the WAP push permission is
fixed first by moving the SMS role away and back (the fix to try before it goes into the image). JSON report.
Usage: python messaging_check.py IMAGE_DIR [--grant]
"""

import json
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

NETWORK = {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}}


def tap_view(device: SpikeDevice, resource: str) -> bool:
    device.shell("uiautomator dump /sdcard/ui.xml >/dev/null")
    xml = device.shell("cat /sdcard/ui.xml")
    match = re.search(rf'resource-id="[^"]*{resource}"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', xml)
    if not match:
        return False
    x1, y1, x2, y2 = map(int, match.groups())
    device.shell(f"input tap {(x1 + x2) // 2} {(y1 + y2) // 2}")
    return True


def main(image_dir: str, grant: bool) -> dict:
    report = {}
    device = SpikeDevice(image_dir, adb_port=6800, name="a5-messaging", network=NETWORK)
    try:
        device.start()
        time.sleep(40)
        report["appop_before"] = device.shell("appops get com.android.messaging RECEIVE_WAP_PUSH")
        if grant:
            # The system's SmsApplication sets the default app's exclusive app ops when the role moves.
            report["grant"] = device.shell("cmd role remove-role-holder android.app.role.SMS com.android.messaging; "
                                           "sleep 2; cmd role add-role-holder android.app.role.SMS com.android.messaging; "
                                           "sleep 3; am force-stop com.android.messaging")
            report["appop_after"] = device.shell("appops get com.android.messaging RECEIVE_WAP_PUSH")
        device.shell("logcat -c; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        device.client.call("modem.sms.deliver", {"sender": "+79001234567", "text": "Проверка уведомления"})
        time.sleep(8)
        report["notification"] = device.shell("dumpsys notification --noredact | grep -c 'pkg=com.android.messaging'")
        report["sms_application_log"] = device.shell("logcat -d | grep -iE 'SmsApplication' | tail -3").splitlines()
        device.shell("am start -a android.intent.action.SENDTO -d smsto:+79161234567 --es sms_body 'Из Messaging'")
        time.sleep(6)
        report["old_sdk_dialog"] = tap_view(device, "android:id/button1")
        time.sleep(2)
        report["send_tapped"] = tap_view(device, "send_message_button")
        time.sleep(8)
        report["messaging_log"] = device.shell("logcat -d | grep -iE 'MessagingApp.*(Unsatisfied|isDefaultSmsApp|send)' "
                                               "| tail -3").splitlines()
        modem_log = (device.dir / "modem.log").read_text(encoding="utf-8").splitlines()
        report["modem_sent"] = [l for l in modem_log if " sms " in l]
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(sys.argv[1], "--grant" in sys.argv), indent=2, ensure_ascii=False))
