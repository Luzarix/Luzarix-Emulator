# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Measurements of `release_numbers.py` with a moving picture: scrolling, high refresh rates, videos."""

from __future__ import annotations

import re
import time

from numbers_costs import GraphicsLoad, HostMeter, crashes, gfxinfo, guest_busy
from numbers_parts import KEPT, SETTINGS, rest
from numbers_window import window_of

HOME = "input keyevent HOME"
RATE = "dumpsys display | grep -m1 -o 'DisplayDeviceInfo{.*' | grep -o 'fps=[0-9.]*' | sort -u"
VIDEOS = {"avc": "avc.mp4", "hevc": "hevc.mp4", "vp9": "vp9.webm"}
MAKERS = ("luzarix", "android")
PLAYED = re.compile(r"shown (\d+) out_of_order (\d+) .*first_ms (\d+) seconds ([\d.]+) fps ([\d.]+)")
PACES = (30, 60)            # pictures a second somebody watches
LATE = re.compile(r"pace \d+ late (\d+)")
PLAYER_ENDS = 60            # seconds after which the player gives up a video that is not over


def swipes(device, rounds: int, move_ms: int = 250, rest_s: float = 0.4) -> None:
    """Up and down over half of the screen, made inside the device: no call through the service disturbs the numbers."""
    display = device.call("display.info")["displays"][0]
    x, low, high = display["width"] // 2, display["height"] * 3 // 4, display["height"] // 4
    device.shell(f"for i in $(seq {rounds}); do cmd input swipe {x} {low} {x} {high} {move_ms}; sleep {rest_s}; "
                 f"cmd input swipe {x} {high} {x} {low} {move_ms}; sleep {rest_s}; done", timeout=600)


def app_list(device, rounds: int) -> None:
    """A finger opens the launcher's list of apps, HOME closes it. The list does not scroll, and a finger that goes down on the
    home screen pulls the notifications: then another program draws."""
    display = device.call("display.info")["displays"][0]
    x, low, high = display["width"] // 2, display["height"] * 3 // 4, display["height"] // 4
    device.shell(f"for i in $(seq {rounds}); do cmd input swipe {x} {low} {x} {high} 250; sleep 0.5; {HOME}; sleep 0.5; done", timeout=600)


class Cost:
    """What the guest and its processes on the host use while something runs."""

    def __init__(self, bench, device, info: dict):
        self.device, self.processors = device, int(device.shell("nproc"))
        self.before, self.host = device.shell("cat /proc/stat"), HostMeter(bench, info)

    def read(self) -> dict:
        host = self.host.read()
        return {"guest_busy": guest_busy(self.before, self.device.shell("cat /proc/stat"), self.processors), "host": host}


def moving(bench, device, info: dict, window, package: str, start: str, move) -> dict:
    device.shell(start)
    time.sleep(3)
    move(device, 1)             # what is drawn for the first time is slower
    time.sleep(1)
    device.shell(f"dumpsys gfxinfo {package} reset >/dev/null")
    graphics, cost = GraphicsLoad(), Cost(bench, device, info)
    began, began_us = time.monotonic(), window.now_us()
    move(device, bench.waits.swipes)
    pace = window.pace_since(began_us)
    time.sleep(max(0.0, bench.waits.work - (time.monotonic() - began)))
    used, card = cost.read(), graphics.read(bench.processes(info))
    return {"android": gfxinfo(device.shell(f"dumpsys gfxinfo {package}")), "window": pace, **used,
            "graphics_card": card}


def scroll(bench, mode: str | None = None) -> None:
    """The list of Settings scrolls, the launcher's list of apps opens and closes, in an open window: frame times, jank,
    processors. Nearly every frame of the window is one of the app that is measured."""
    device, info = bench.running(mode=mode)
    rest(bench, info, bench.waits.settled)
    with window_of(device) as window:
        time.sleep(2)
        bench.note("power", device.call("vm.status").get("power"))
        bench.note("settings", moving(bench, device, info, window, "com.android.settings", SETTINGS, swipes))
        bench.note("app_list", moving(bench, device, info, window, "com.android.launcher3", HOME, app_list))
    bench.note("events", crashes(device))


def scroll_on_processor(bench) -> None:
    """The same when the guest's processor draws."""
    scroll(bench, "guest-cpu")


def rates(bench) -> None:
    """90 and 120 Hz: how many frames a second reach the window while a list rolls out after a flick, and while a finger drags
    it (there the pace of the finger's own movements is a limit too)."""
    for hz in (90, 120):
        device, info = bench.running(profile="performance", display={"keep_on": True, "refresh_hz": hz})
        rest(bench, info, bench.waits.settled)
        with window_of(device) as window:
            device.shell(SETTINGS)
            time.sleep(3)
            moved = {}
            for name, move_ms, rest_s in (("flicked", 80, 1.2), ("dragged", 1500, 0.1)):
                cost, began_us = Cost(bench, device, info), window.now_us()
                swipes(device, bench.waits.drags, move_ms, rest_s)
                moved[name] = {"window": window.pace_since(began_us), **cost.read()}
        bench.note(f"hz_{hz}", {"display_says": device.call("display.info")["displays"][0]["refresh_hz"],
                                "android_says": device.shell(RATE).split(),
                                "power": device.call("vm.status").get("power"), **moved})
        bench.delete(info)


def player_says(said: str) -> dict | None:
    """The player's numbers; `None` when the video did not play. One that is not over after a minute has a speed too."""
    opened, whole = re.search(r"codec (\S+) open_ms (\d+)", said), PLAYED.search(said)
    cut = re.search(r"STALLED fed \d+ shown (\d+)", said)
    if not opened or not (whole or cut) or (cut and int(cut[1]) == 0):
        return None
    found = {"codec": [opened[1]], "open_ms": int(opened[2])}
    if not whole:
        return found | {"shown": int(cut[1]), "per_second": round(int(cut[1]) / PLAYER_ENDS, 1), "given_up_after_s": PLAYER_ENDS}
    shown, wrong, first, seconds, speed = whole.groups()
    return found | {"first_ms": int(first), "shown": int(shown), "out_of_order": int(wrong), "seconds": float(seconds),
                    "per_second": float(speed)}


def played(bench, device, info: dict, file: str, codec: str, pace: int | None = None) -> dict:
    """The player's numbers and what they cost; with `pace` it shows that many pictures a second."""
    cost, how = Cost(bench, device, info), f"surface pace={pace}" if pace else "surface"
    said = device.shell(f"su 0 sh -c 'cd {KEPT}; CLASSPATH={KEPT}/check.jar timeout 90 app_process / VideoCheck play {file} {codec} "
                        f"{how} 2>&1'", 120)
    used = cost.read()
    found, late = player_says(said), LATE.search(said)
    if found and late:
        found["late"] = int(late[1])
    return found | used if found else {"said": [said[-600:]]}


def compared(bench, videos: dict[str, tuple[str, int | None]]):
    """Each 1080p video through the graphics card's decoder and through Android's own one, in turns that change with the round."""
    device, info = bench.running(devices={"video_decoding": True})
    device.adb("push", str(bench.options.player), f"{KEPT}/check.jar", timeout=300)
    for file in VIDEOS.values():
        device.adb("push", str(bench.options.videos / file), f"{KEPT}/{file}", timeout=300)
    rest(bench, info, bench.waits.settled)
    makers = MAKERS if bench.options.round % 2 else MAKERS[::-1]
    failed = []
    for key, (name, pace) in videos.items():
        found = {maker: played(bench, device, info, VIDEOS[name], f"c2.{maker}.{name}.decoder", pace) for maker in makers}
        bench.note(key, found)
        failed += [f"{key} {maker}: {seen['said'][0][-200:]}" for maker, seen in found.items() if "said" in seen]
    bench.note("decoding", device.call("vm.status").get("video"))
    if failed:
        raise RuntimeError(f"videos that did not play: {failed}")


def video(bench) -> None:
    """As fast as they go."""
    compared(bench, {name: (name, None) for name in VIDEOS})


def video_watched(bench) -> None:
    """At the speeds somebody watches them: what each decoder costs then."""
    compared(bench, {f"{name}_{pace}": (name, pace) for name in VIDEOS for pace in PACES})
