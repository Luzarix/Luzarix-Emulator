# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Spike helper: host-side input through crosvm virtio-input devices (patch 0002), no ADB.

Serves two named pipes that crosvm connects to as a client: a multitouch screen and a keyboard.
Commands are read from <commands file>, one per line:
  tap X Y | swipe X1 Y1 X2 Y2 MS | text ASCII-TEXT | key KEYNAME
Events: virtio_input_event = u16 type, u16 code, i32 value (little endian), like evdev.
Usage: python input_feeder.py <touch pipe> <keyboard pipe> <commands file>
"""
import ctypes
import os
import random
import struct
import sys
import threading
import time
from ctypes import wintypes

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.CreateNamedPipeW.restype = wintypes.HANDLE
EV_SYN, EV_KEY, EV_ABS = 0, 1, 3
SYN_REPORT, BTN_TOUCH = 0, 0x14A
ABS_X, ABS_Y, ABS_MT_SLOT, ABS_MT_X, ABS_MT_Y, ABS_MT_TRACKING_ID = 0x00, 0x01, 0x2F, 0x35, 0x36, 0x39
KEYS = {**{c: code for c, code in zip("1234567890", [2, 3, 4, 5, 6, 7, 8, 9, 10, 11])},
        **{c: code for c, code in zip("qwertyuiop", range(16, 26))},
        **{c: code for c, code in zip("asdfghjkl", range(30, 39))},
        **{c: code for c, code in zip("zxcvbnm", range(44, 51))},
        " ": 57, "-": 12, "=": 13, ".": 52, ",": 51, "/": 53, ";": 39, "'": 40}
NAMED = {"ENTER": 28, "BACK": 158, "HOME": 102, "BACKSPACE": 14, "SHIFT": 42, "TAB": 15}
SHIFTED = {"!": "1", "@": "2", "#": "3", "?": "/", ":": ";", '"': "'", "_": "-", "+": "="}


class Pipe:
    def __init__(self, name):
        self.name = name
        self.handle = None
        self.lock = threading.Lock()
        threading.Thread(target=self._accept, daemon=True).start()

    def _accept(self):
        handle = k32.CreateNamedPipeW(self.name, 3, 0, 1, 65536, 65536, 0, None)
        k32.ConnectNamedPipe(handle, None)
        self.handle = handle
        print(f"connected {self.name}", flush=True)

    def send(self, events):
        while self.handle is None:
            time.sleep(0.05)
        data = b"".join(struct.pack("<HHi", t, c, v) for t, c, v in events)
        written = wintypes.DWORD()
        with self.lock:
            k32.WriteFile(self.handle, data, len(data), ctypes.byref(written), None)


def touch_frame(pipe, x, y, down, tracking=1):
    events = [(EV_ABS, ABS_MT_SLOT, 0)]
    if down:
        events += [(EV_ABS, ABS_MT_TRACKING_ID, tracking), (EV_ABS, ABS_MT_X, x), (EV_ABS, ABS_MT_Y, y),
                   (EV_KEY, BTN_TOUCH, 1), (EV_ABS, ABS_X, x), (EV_ABS, ABS_Y, y)]
    else:
        events += [(EV_ABS, ABS_MT_TRACKING_ID, -1), (EV_KEY, BTN_TOUCH, 0)]
    pipe.send(events + [(EV_SYN, SYN_REPORT, 0)])


def tap(pipe, x, y):
    """A finger tap: small jitter, 2-4 move frames over 60-120 ms, then release."""
    x, y = x + random.randint(-2, 2), y + random.randint(-2, 2)
    touch_frame(pipe, x, y, True, random.randint(1, 60000))
    for _ in range(random.randint(2, 4)):
        time.sleep(random.uniform(0.015, 0.03))
        touch_frame(pipe, x + random.randint(-1, 1), y + random.randint(-1, 1), True)
    time.sleep(random.uniform(0.01, 0.03))
    touch_frame(pipe, x, y, False)


def swipe(pipe, x1, y1, x2, y2, ms):
    steps = max(5, ms // 12)
    touch_frame(pipe, x1, y1, True, random.randint(1, 60000))
    for i in range(1, steps + 1):
        eased = 0.5 - 0.5 * __import__("math").cos(3.14159 * i / steps)
        touch_frame(pipe, int(x1 + (x2 - x1) * eased), int(y1 + (y2 - y1) * eased), True)
        time.sleep(ms / steps / 1000)
    touch_frame(pipe, x2, y2, False)


def key(pipe, code, shift=False):
    events = [(EV_KEY, 42, 1), (EV_SYN, SYN_REPORT, 0)] if shift else []
    pipe.send(events + [(EV_KEY, code, 1), (EV_SYN, SYN_REPORT, 0)])
    time.sleep(random.uniform(0.03, 0.08))
    pipe.send([(EV_KEY, code, 0), (EV_SYN, SYN_REPORT, 0)] + ([(EV_KEY, 42, 0), (EV_SYN, SYN_REPORT, 0)] if shift else []))
    time.sleep(random.uniform(0.04, 0.12))


def text(pipe, value):
    for char in value:
        base = SHIFTED.get(char, char.lower())
        if base in KEYS:
            key(pipe, KEYS[base], shift=char in SHIFTED or char.isupper())


def run(touch_name, keyboard_name, commands_path):
    touch, keyboard = Pipe(touch_name), Pipe(keyboard_name)
    offset = 0
    while True:
        if os.path.exists(commands_path) and os.path.getsize(commands_path) > offset:
            with open(commands_path, encoding="utf-8") as f:
                f.seek(offset)
                lines = f.read()
                offset = f.tell()
            for line in lines.splitlines():
                parts = line.split(" ", 1)
                if parts[0] == "tap":
                    tap(touch, *map(int, parts[1].split()))
                elif parts[0] == "swipe":
                    swipe(touch, *map(int, parts[1].split()))
                elif parts[0] == "text":
                    text(keyboard, parts[1])
                elif parts[0] == "key":
                    key(keyboard, NAMED[parts[1].strip()])
                print(f"done {line}", flush=True)
        time.sleep(0.1)


if __name__ == "__main__":
    run(*sys.argv[1:4])
