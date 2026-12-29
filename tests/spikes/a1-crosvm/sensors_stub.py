# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Spike helper: stand-in for Cuttlefish `sensors_simulator` over crosvm named-pipe consoles.

hvc18 (control): the guest HAL sends `list-sensors`; we answer with the sensor mask.
hvc19 (data): once listed, one report per sensor every second, `name:values\n`.
Message: u32 (command | is_response << 31), u32 payload size, payload (common/libs/transport/channel.h).
Usage: python sensors_stub.py <control pipe> <data pipe>
"""
import ctypes
import struct
import sys
import threading
import time
from ctypes import wintypes

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
INVALID = wintypes.HANDLE(-1).value
UPDATE_HAL = 2
MASK = sum(1 << i for i in (0, 1, 2, 4, 5, 6, 7, 8))
REPORTS = [("acceleration", "0.00:9.81:0.00"), ("gyroscope", "0.00:0.00:0.00"),
           ("magnetic", "0.00:5.90:-48.40"), ("temperature", "25.0"), ("proximity", "1.0"),
           ("light", "300.0"), ("pressure", "1013.25"), ("humidity", "40.0")]
listed = threading.Event()


def open_pipe(name):
    while True:
        handle = k32.CreateFileW(name, 0xC0000000, 0, None, 3, 0, None)
        if handle not in (None, INVALID):
            print(f"connected {name}", flush=True)
            return handle
        time.sleep(0.2)


def read_exact(handle, size):
    data = b""
    buf = ctypes.create_string_buffer(size)
    got = wintypes.DWORD()
    while len(data) < size:
        if not k32.ReadFile(handle, buf, size - len(data), ctypes.byref(got), None) or not got.value:
            raise EOFError
        data += buf.raw[:got.value]
    return data


def send(handle, payload):
    message = struct.pack("<II", UPDATE_HAL | (1 << 31), len(payload)) + payload
    written = wintypes.DWORD()
    k32.WriteFile(handle, message, len(message), ctypes.byref(written), None)


def control(name):
    handle = open_pipe(name)
    while True:
        word, size = struct.unpack("<II", read_exact(handle, 8))
        payload = read_exact(handle, size) if size else b""
        print(f"control: command {word & 0x7FFFFFFF} {payload[:40]!r}", flush=True)
        if payload.startswith(b"list-sensors"):
            send(handle, f"{MASK}\n".encode())
            listed.set()


def data(name):
    handle = open_pipe(name)
    listed.wait()
    while True:
        for sensor, values in REPORTS:
            send(handle, f"{sensor}:{values}\n".encode())
        time.sleep(1)


if __name__ == "__main__":
    threading.Thread(target=control, args=(sys.argv[1],), daemon=True).start()
    threading.Thread(target=data, args=(sys.argv[2],), daemon=True).start()
    threading.Event().wait()
