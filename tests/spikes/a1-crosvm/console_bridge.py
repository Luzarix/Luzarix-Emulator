# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Spike helper: interactive guest console over the crosvm named-pipe UART.

Output of the console goes to <log>; every new line appended to <commands> is sent to the guest.
One thread polls with PeekNamedPipe: on a synchronous handle a blocked ReadFile would hold back
every WriteFile from another thread.
Usage: python console_bridge.py <pipe> <log> <commands>
"""
import ctypes
import os
import sys
import time
from ctypes import wintypes

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE
INVALID = wintypes.HANDLE(-1).value


def connect(name):
    while True:
        handle = k32.CreateFileW(name, 0xC0000000, 0, None, 3, 0, None)
        if handle not in (None, INVALID):
            return handle
        time.sleep(0.1)


def available(handle):
    count = wintypes.DWORD()
    if not k32.PeekNamedPipe(handle, None, 0, None, ctypes.byref(count), None):
        return -1
    return count.value


def new_commands(path, offset):
    if not os.path.exists(path) or os.path.getsize(path) <= offset:
        return b"", offset
    with open(path, "rb") as f:
        f.seek(offset)
        data = f.read()
    return data.replace(b"\r\n", b"\n").replace(b"\n", b"\r"), offset + len(data)


def bridge(pipe, log_path, commands_path):
    handle = connect(pipe)
    offset = os.path.getsize(commands_path) if os.path.exists(commands_path) else 0
    buf = ctypes.create_string_buffer(65536)
    done = wintypes.DWORD()
    with open(log_path, "ab", buffering=0) as log:
        while True:
            size = available(handle)
            if size < 0:
                return
            if size:
                k32.ReadFile(handle, buf, min(size, 65536), ctypes.byref(done), None)
                log.write(buf.raw[:done.value])
            data, offset = new_commands(commands_path, offset)
            if data:
                k32.WriteFile(handle, data, len(data), ctypes.byref(done), None)
            if not size and not data:
                time.sleep(0.05)


if __name__ == "__main__":
    bridge(*sys.argv[1:4])
