# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The check of `block_check.py` for a running device that is saved: it goes on, and a suspended one comes back.

Packets keep coming for the device while it stands still: that is where a device of crosvm that was stopped in the middle
of a read once ended the whole machine (crosvm patch 0027). Sound is played and recorded the whole time: a saved stream
once could not go on (0028), the queue it left behind let no sound through any more (0029), and Android waited for ever once
the computer had played all it was given (rom/kernel/patches/0003).
"""

from __future__ import annotations

import re
import socket
import threading
import time

from device_checks import until
from luzarix_emulator import ApiError

SNAPSHOT = "block-check"
START_LIMIT_S = 1200
REACH = "ping -c 1 -W 2 10.0.2.2 >/dev/null && echo reached"
BOOT_ID = "cat /proc/sys/kernel/random/boot_id"
PLAYED = "su 0 grep virtsnd-tx /proc/interrupts"    # they grow with every piece of sound the computer has taken


class Sender:
    """A server of this computer that sends to whoever connects for as long as the connection lasts."""

    def __init__(self) -> None:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
            probe.connect(("192.0.2.1", 9))  # nothing is sent: only the address of the way out is asked
            self.host = probe.getsockname()[0]
        self.server = socket.create_server(("0.0.0.0", 0))
        self.port = self.server.getsockname()[1]
        threading.Thread(target=self.accept, daemon=True).start()

    def accept(self) -> None:
        while True:
            try:
                threading.Thread(target=self.send, args=(self.server.accept()[0],), daemon=True).start()
            except OSError:
                return

    @staticmethod
    def send(connection: socket.socket) -> None:
        with connection:
            try:
                while True:
                    connection.sendall(bytes(4096))
                    time.sleep(0.05)
            except OSError:
                return


def alive(device) -> dict:
    """Seconds until the agent, ADB, the network and the sensors of the device work again."""
    agent = until(lambda: device.call("agent.health")["connected"], 60)
    began = time.time()
    device.connect_adb()
    return {"agent": agent, "adb": round(time.time() - began, 1),
            "network": until(lambda: "reached" in device.shell(REACH), 60),
            "sensors": until(lambda: device.call("sensor.model.status")["rate_hz"] > 0, 30)}


def use_sound(device) -> None:
    """Android's list of ringtones, which plays the chosen one, and a program that records past Android's mixer."""
    device.call("audio.output.set", {"volume": 0})          # the check is silent on this computer
    device.shell("input keyevent WAKEUP; cmd media_session volume --stream 3 --set 10 >/dev/null 2>&1; "
                 "am force-stop com.android.soundpicker; "      # the list from its top: its end opens the files
                 "am start -a android.intent.action.RINGTONE_PICKER >/dev/null 2>&1")
    device.shell("su 0 sh -c 'nohup tinycap /dev/null -T 600 >/dev/null 2>&1 &'")
    time.sleep(3)


def plays(device) -> bool:
    """Whether Android plays the next ringtone. It still does when the device is saved right after."""
    def heard() -> bool:
        before = device.shell(PLAYED)
        time.sleep(1)
        return device.shell(PLAYED) != before != "" and device.call("audio.status")["playing"]

    device.shell("input keyevent DPAD_DOWN; input keyevent DPAD_CENTER")
    return until(heard, 15) is not None


def records(device) -> bool:
    """Whether a new recording gets sound. One that ran during a save may end: it has missed a piece."""
    device.shell("su 0 pkill -x tinycap")
    return until(lambda: re.search(r"Captured [1-9]", device.shell("su 0 tinycap /dev/null -T 1 2>&1")), 20) is not None


def refused_sleep(device) -> str:
    """The kind of the refusal where a running device cannot be saved: with any graphics but `guest-cpu`. Else empty."""
    if device.call("vm.status")["graphics"]["mode"] == "guest-cpu":
        return ""
    try:
        device.client.call("devices.suspend", {"device": device.id}, timeout=START_LIMIT_S)
    except ApiError as error:
        return error.kind
    return "it was saved"


def wake(device) -> float | None:
    """Seconds until the suspended device runs again."""
    target = {"device": device.id}
    device.client.call("devices.start", target, timeout=START_LIMIT_S)
    return until(lambda: device.client.call("devices.get", target)["state"] == "running", START_LIMIT_S)


def saving(device) -> dict:
    refused = refused_sleep(device)
    if refused:
        seen = {"refused": refused, "after": alive(device)}
        return {**seen, "expect": {"says it cannot": refused == "not_supported",
                                   "goes on": None not in seen["after"].values()}}
    sender = Sender()
    target = {"device": device.id}
    seen: dict = {"boot": device.shell(BOOT_ID)}

    def stand_still(method: str, **params) -> float:
        device.shell(f"nohup nc {sender.host} {sender.port} >/dev/null 2>&1 &")
        began = time.time()
        device.client.call(method, {**target, **params}, timeout=START_LIMIT_S)
        return round(time.time() - began, 1)

    try:
        use_sound(device)
        sound = [plays(device)]
        seen["saved_s"] = stand_still("snapshots.save", name=SNAPSHOT)
        seen["after_save"] = alive(device)
        sound.append(plays(device))
        seen["suspended_s"] = stand_still("devices.suspend")
        began = time.time()
        back = wake(device)
        seen["started_s"] = round(time.time() - began, 1)
        seen["after_suspend"] = alive(device)
        sound.append(plays(device))
        recorded = records(device)
    finally:
        sender.server.close()
        device.shell("input keyevent BACK; su 0 pkill -x tinycap")
    device.client.call("snapshots.delete", {**target, "name": SNAPSHOT})
    whole = [None not in seen[when].values() for when in ("after_save", "after_suspend")]
    return {**seen, "sound": sound, "expect": {
        "goes on after a save": whole[0], "comes back": back is not None and whole[1],
        "the same Android": device.shell(BOOT_ID) == seen["boot"] != "",
        "Android plays": all(sound), "recording": recorded}}


CHECKS = {"saving": saving}
