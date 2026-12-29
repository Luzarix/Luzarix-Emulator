# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The checks of `block_check.py`: each takes the device and returns what it saw, with `expect` = {what: passed}."""

from __future__ import annotations

import hashlib
import os
import socket
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

CAMERA_APP = "am start -W -a android.media.action.STILL_IMAGE_CAMERA"
SETTINGS = "am start -W -a android.settings.SETTINGS"
ANDROID_ROTATION = "dumpsys window displays | grep -o -m1 'mCurrentRotation=[A-Z_0-9]*'"
MIB = 1 << 20
LEAST_TAKEN = 100  # MiB; a device at rest moves by up to 16


def until(ready, limit: float, step: float = 1.0) -> float | None:
    """Seconds until `ready()` holds; `None` when it does not within `limit`."""
    began = time.time()
    while time.time() - began < limit:
        if ready():
            return round(time.time() - began, 1)
        time.sleep(step)
    return None


def health(device) -> dict:
    agent = until(lambda: device.call("agent.health")["connected"], 60)
    status, issues = device.call("vm.status"), device.call("vm.health")
    denials = device.shell("su 0 dmesg | grep 'avc: *denied' | sed -E 's/.*(scontext=.*)/\\1/' | sort | uniq -c | sort -rn | head -12")
    return {"agent_after_s": agent, "graphics": status.get("graphics"), "issues": issues.get("issues"),
            "denials": denials.splitlines(), "image": device.shell("getprop ro.build.display.id"),
            "expect": {"agent": agent is not None, "no issues": not issues.get("issues")}}


def settled(device) -> int:
    """The memory of the device in MiB once Android stopped taking more: right after its start it still grows by hundreds."""
    seen = [device.call("vm.stats")["memory"]["host_resident_mib"]]

    def quiet() -> bool:
        seen.append(device.call("vm.stats")["memory"]["host_resident_mib"])
        return len(seen) > 3 and max(seen[-3:]) - min(seen[-3:]) < 16

    until(quiet, 120, 5)
    return seen[-1]


def memory(device) -> dict:
    module = device.shell("su 0 lsmod | grep virtio_balloon")
    agent_log = device.shell("su 0 dmesg | grep 'luzarix-agentd' | tail -5")
    at_first = device.call("vm.stats")
    before = settled(device)
    device.shell("su 0 sh -c 'mkdir -p /data/local/tmp/fill && mount -t tmpfs -o size=700m tmpfs /data/local/tmp/fill "
                 "&& dd if=/dev/zero of=/data/local/tmp/fill/a bs=1M count=600'", 120)
    time.sleep(3)
    filled = device.call("vm.stats")["memory"]["host_resident_mib"]
    device.shell("su 0 umount /data/local/tmp/fill")
    taken = filled - before   # less than 600: some of it the device already had
    seen = []

    def came_back() -> bool:
        seen.append(device.call("vm.stats")["memory"]["host_resident_mib"])
        return filled - seen[-1] >= 0.8 * taken

    # Android hands free memory back in pieces: how long that takes depends on how busy the computer is.
    after = until(came_back, 60, 2)
    return {"module": module, "agent_log": agent_log.splitlines(), "stats": at_first, "settled_mib": before, "filled_mib": filled,
            "freed_mib": seen[-1], "freed_after_s": after, "lowest_mib": min(seen),
            "expect": {"driver": bool(module), "took enough to tell": taken >= LEAST_TAKEN, "came back": after is not None}}


def rotation(device) -> dict:
    device.shell(SETTINGS)
    time.sleep(3)
    upright = device.call("display.info")["displays"][0]
    turned = device.call("display.rotate", {"rotation": "landscape"})
    settled = until(lambda: device.call("display.info")["displays"][0]["turns"] == 1, 10)
    android = until(lambda: "ROTATION_0" not in device.shell(ANDROID_ROTATION), 10, 0.3)
    seen = device.shell(ANDROID_ROTATION)
    time.sleep(1)
    picture = device.screenshot("landscape")
    device.call("display.rotate", {"rotation": "portrait"})
    back = until(lambda: device.call("display.info")["displays"][0]["turns"] == 0, 10)
    android_back = until(lambda: "ROTATION_0" in device.shell(ANDROID_ROTATION), 10, 0.3)
    device.call("display.rotate", {"rotation": None})
    return {"upright": upright, "turned": turned, "turned_after_s": settled, "back_after_s": back, "picture": picture,
            "android": {"turned_after_s": android, "back_after_s": android_back, "seen": seen},
            "expect": {"upright at first": upright["turns"] == 0, "turned": settled is not None, "back": back is not None,
                       "Android turned": android is not None, "Android back": android_back is not None}}


def clipboard(device) -> dict:
    text = "Привет, Luzarix 🙂\nsecond line"
    device.call("agent.clipboard.set", {"text": text})
    got = device.call("agent.clipboard.get")
    empty = device.call("agent.clipboard.set", {"text": ""})
    traces = device.shell("logcat -d | grep -c 'Привет, Luzarix'")
    log = (device.log()).count("Привет, Luzarix")
    return {"got": got, "set_empty": empty, "in_logcat": traces, "in_runtime_log": log,
            "expect": {"same text": got.get("text") == text, "not in logs": traces == "0" and log == 0}}


def files(device) -> dict:
    source = device.folder / "Отчёт (1).bin"
    source.write_bytes(os.urandom(64 * MIB))
    wanted = hashlib.sha256(source.read_bytes()).hexdigest()
    began = time.time()
    first = device.call("file.put", {"file": str(source)})["name"]
    speed = round(64 / (time.time() - began), 1)
    second = device.call("file.put", {"file": str(source)})["name"]
    sums = [device.shell(f"sha256sum '/sdcard/Download/{name}'").split(" ")[0] for name in (first, second)]
    listed = device.shell("ls -l /sdcard/Download")
    source.unlink()
    return {"names": [first, second], "mib_per_s": speed, "listed": listed.splitlines(),
            "expect": {"same bytes": sums == [wanted, wanted], "own names": first != second,
                       "nothing left": ".part" not in device.shell("ls -a /sdcard/Download")}}


def install(device) -> dict:
    apk = os.environ.get("LUZ_CHECK_APK", dev_path("build", "luzarix-apps", "LuzarixIme.apk"))
    done = device.call("app.install", {"files": [str(Path(apk))]})
    broken = device.folder / "broken.apk"
    broken.write_bytes(Path(apk).read_bytes()[:3000])
    refused = device.refused("app.install", {"files": [str(broken)]})
    other = device.folder / "no-app.json"
    other.write_text("{}", encoding="utf-8")
    not_apk = device.refused("app.install", {"files": [str(other)]})
    return {"done": done, "broken": refused, "not_apk": not_apk,
            "expect": {"installed": bool(done.get("package")), "broken refused": refused != "",
                       "other file refused": not_apk == "invalid_params"}}


def sound(device) -> dict:
    before = device.call("audio.status")
    device.call("audio.output.set", {"volume": 0})          # the check is silent on this computer
    device.shell("input keyevent KEYCODE_VOLUME_UP")
    device.shell("cmd media_session volume --stream 3 --set 10 >/dev/null 2>&1; "
                 "am start -a android.intent.action.RINGTONE_PICKER >/dev/null 2>&1")

    # Until the list is on the screen, which takes long on a full computer, the keys go to the app behind it.
    until(lambda: "RingtonePicker" in device.shell("dumpsys window | grep mCurrentFocus"), 45)

    def chosen_plays() -> bool:
        device.shell("input keyevent DPAD_DOWN; input keyevent DPAD_CENTER")
        return until(lambda: device.call("audio.status")["playing"], 4, 0.3) is not None

    playing = until(chosen_plays, 45)
    device.shell("input keyevent BACK")
    device.call("audio.output.set", {"volume": 30, "muted": True})
    after = device.call("audio.status")
    cards = device.shell("cat /proc/asound/cards")
    return {"before": before, "playing_after_s": playing, "after": after, "cards": cards,
            "expect": {"silence at first": before["input"] == "silence", "Android plays": playing is not None,
                       "kept": after["volume"] == 30 and after["muted"]}}


def fingerprint(device) -> dict:
    status = device.call("biometric.status")
    touched = device.refused("biometric.touch", {"finger": 1})
    reader = device.shell("pm list features | grep fingerprint")
    return {"status": status, "reader": reader, "expect": {"no finger yet": status == {"enrolled": []},
            "a touch nobody waits for": touched == "", "Android has a reader": bool(reader)}}


def quadrants(path: Path) -> None:
    """A picture whose corners differ: red, green / blue, white, seen upright."""
    picture = Image.new("RGB", (640, 480))
    for corner, colour in [((0, 0), (255, 0, 0)), ((320, 0), (0, 255, 0)), ((0, 240), (0, 0, 255)),
                           ((320, 240), (255, 255, 255))]:
        picture.paste(colour, (*corner, corner[0] + 320, corner[1] + 240))
    picture.save(path)


def camera(device) -> dict:
    first = device.call("camera.status")
    mounts = device.shell("su 0 mount | grep -i camera").splitlines()
    listed = device.shell("dumpsys media.camera | grep -E 'Number of camera devices|Facing|supportedHardwareLevel' | head")
    device.shell("input keyevent WAKEUP; for right in CAMERA RECORD_AUDIO ACCESS_FINE_LOCATION ACCESS_COARSE_LOCATION; "
                 "do pm grant app.grapheneos.camera android.permission.$right; done")
    device.shell(CAMERA_APP)

    def in_use() -> bool:
        if device.call("camera.status")["back"]:
            return True
        device.tap_text("NEXT", 0)                          # the app's question about places, once per device
        return False

    used = until(in_use, 45)
    time.sleep(4)
    pictures = [device.screenshot("camera-test-picture")]
    image = device.folder / "corners.png"
    quadrants(image)
    device.call("camera.source.set", {"source": "image", "path": str(image)})
    time.sleep(4)
    pictures.append(device.screenshot("camera-image"))
    log = device.shell("logcat -d -s luzarix-camera | tail -12")
    device.shell("input keyevent HOME")
    released = until(lambda: not device.call("camera.status")["back"], 20)
    device.call("camera.source.set", {"source": "test_picture"})
    crashes = device.shell("logcat -d -b crash | grep -i -c camera")
    return {"first": first, "mounts": mounts, "listed": listed.splitlines(), "used_after_s": used,
            "released_after_s": released, "log": log.splitlines(), "pictures": pictures, "crashes": crashes,
            "webcams_listed": len(device.call("camera.webcams")["webcams"]),
            "expect": {"connected": first["ready"], "test picture first": first["source"] == "test_picture",
                       "an app uses it": used is not None, "let go": released is not None, "no crash": crashes == "0"}}


def input_and_text(device) -> dict:
    def in_front(name: str, limit: float) -> float | None:
        return until(lambda: name in device.shell("dumpsys window | grep -m1 mCurrentFocus"), limit)

    device.shell(SETTINGS)
    settings = in_front("settings", 30)
    device.call("input.key", {"key": "KEY_HOMEPAGE", "action": "press"})
    home = in_front("auncher", 30)
    swipe = [{"action": "down", "pointer": 0, "x": 540, "y": 1500}]
    swipe += [{"action": "move", "pointer": 0, "x": 540, "y": 1500 - 80 * step} for step in range(1, 14)]
    swipe += [{"action": "up", "pointer": 0, "x": 540, "y": 460}]
    trees = []

    def has_tree() -> bool:   # empty while one window gives way to the next
        trees.append(len(device.call("agent.ui.tree").get("xml", "")))
        return trees[-1] > 500

    drawn = until(has_tree, 20)
    device.call("input.touch", {"events": swipe})
    time.sleep(2)
    # Android's own judgement: it asked its check pages over this network.
    validated = until(lambda: "IS_VALIDATED" in device.shell("dumpsys connectivity | grep NetworkAgentInfo"), 40)
    return {"settings_after_s": settings, "home_after_s": home, "tree_bytes": trees[-1], "tree_after_s": drawn,
            "picture": device.screenshot("after-swipe"),
            "net": device.call("net.status"), "internet_after_s": validated,
            "expect": {"settings": settings is not None, "home key": home is not None,
                       "the screen's tree": drawn is not None, "internet": validated is not None}}


def adb_servers(device) -> dict:
    """A second ADB server of this computer works with the device at the same time, and the first one keeps its link."""
    with socket.socket() as free:
        free.bind(("127.0.0.1", 0))
        other = ["adb", "-P", str(free.getsockname()[1])]

    def run(server: list[str], *words: str) -> str:
        done = subprocess.run([*server, *words], capture_output=True, timeout=60, creationflags=0x08000000)
        return done.stdout.decode("utf-8", "replace").strip()

    try:
        run(other, "connect", device.serial)
        ready = until(lambda: run(other, "-s", device.serial, "get-state") == "device", 30)
        line = "sleep 3; head -c 4000000 /dev/zero | tr '\\0' x; date +%s"
        with ThreadPoolExecutor() as both:
            began = time.time()
            answers = [both.submit(run, other, "-s", device.serial, "shell", line), both.submit(device.shell, line)]
            lengths = [len(answer.result().rstrip("0123456789")) for answer in answers]
            took = round(time.time() - began, 1)
    finally:
        run(other, "kill-server")
    return {"second_ready_s": ready, "bytes": lengths, "both_took_s": took,
            "expect": {"second server": ready is not None, "both answered": lengths == [4000000, 4000000],
                       "first still there": device.adb("get-state") == "device"}}


CHECKS = {"health": health, "input": input_and_text, "memory": memory, "rotation": rotation, "clipboard": clipboard,
          "files": files, "install": install, "sound": sound, "fingerprint": fingerprint, "camera": camera,
          "adb_servers": adb_servers}
