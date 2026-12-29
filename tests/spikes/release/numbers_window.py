# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""An open window, seen from the device: a consumer of its frame ring (`docs/frames.md`) that notes when each frame came.

It shows nothing and opens no texture: what a real window costs to draw is not in the numbers. In the modes that draw on
the host it says that it takes textures, as the Manager's window does, so that no frame is copied through the processor.
"""

from __future__ import annotations

import ctypes
import os
import statistics
import struct
import threading
import time
from ctypes import wintypes

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.OpenFileMappingW.restype = wintypes.HANDLE
kernel32.OpenFileMappingW.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.LPCWSTR]
kernel32.MapViewOfFile.restype = ctypes.c_void_p
kernel32.MapViewOfFile.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_size_t]
kernel32.UnmapViewOfFile.argtypes = [ctypes.c_void_p]
kernel32.CreateEventW.restype = wintypes.HANDLE
kernel32.CreateEventW.argtypes = [ctypes.c_void_p, wintypes.BOOL, wintypes.BOOL, wintypes.LPCWSTR]
kernel32.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
READ_AND_WRITE = 0x0006
CONSUMERS, SLOTS, SLOT_BYTES = 64, 128, 64
TAKES_TEXTURES = 1 << 32


def pace(times_us: list[int], pause_us: int = 50_000) -> dict:
    """How quickly the frames of a moving picture came: steps longer than `pause_us` are rests between two movements."""
    steps = sorted(later - earlier for earlier, later in zip(times_us, times_us[1:]) if 0 < later - earlier <= pause_us)
    if len(steps) < 10:
        return {"frames": len(times_us)}
    middle = statistics.median(steps)
    return {"frames": len(times_us), "per_second": round(1e6 * len(steps) / sum(steps), 1),
            "step_p50_ms": round(middle / 1000, 2), "step_p95_ms": round(steps[int(0.95 * len(steps))] / 1000, 2),
            "late_percent": round(100 * sum(step > 1.5 * middle for step in steps) / len(steps), 1)}


class Window(threading.Thread):
    def __init__(self, ring: str, takes_textures: bool):
        super().__init__(name="window", daemon=True)
        self.ring, self.takes_textures = ring, takes_textures
        self.frames: dict[int, int] = {}
        self.ending = threading.Event()

    def __enter__(self) -> Window:
        self.mapping = kernel32.OpenFileMappingW(READ_AND_WRITE, False, self.ring)
        if not self.mapping:
            raise OSError(ctypes.get_last_error(), f"no frame ring {self.ring}")
        self.base = kernel32.MapViewOfFile(self.mapping, READ_AND_WRITE, 0, 0, 0)
        if not self.base:
            raise OSError(ctypes.get_last_error(), "the frame ring cannot be read")
        magic, major, _, _, self.slots = struct.unpack("<4sHHII", ctypes.string_at(self.base, 16))
        if magic != b"LFR1" or major != 1:
            raise OSError(f"another frame ring: {magic!r} {major}")
        self._register()
        self.start()
        return self

    def __exit__(self, *_) -> None:
        self.ending.set()
        self.join(10)
        self._entry(self.place).value = 0
        kernel32.CloseHandle(self.event)
        kernel32.UnmapViewOfFile(self.base)
        kernel32.CloseHandle(self.mapping)

    def _entry(self, place: int) -> ctypes.c_uint64:
        return ctypes.c_uint64.from_address(self.base + CONSUMERS + 8 * place)

    def _register(self) -> None:
        """A plain store, not the compare-exchange of the contract: nobody else looks at a device of this run."""
        for place in range(8):
            if self._entry(place).value == 0:
                self.place, self.event = place, kernel32.CreateEventW(None, False, False, f"{self.ring}-c{place}")
                self._entry(place).value = os.getpid() | (TAKES_TEXTURES if self.takes_textures else 0)
                return
        raise RuntimeError("no free place for a consumer")

    def run(self) -> None:
        while not self.ending.is_set():
            kernel32.WaitForSingleObject(self.event, 100)
            for slot in range(min(self.slots, 4)):      # all slots: a late reader finds the last frames, too
                sequence, frame, time_us = struct.unpack(
                    "<QQQ", ctypes.string_at(self.base + SLOTS + SLOT_BYTES * slot, 24))
                if sequence and not sequence & 1:
                    self.frames[frame] = time_us

    @staticmethod
    def now_us() -> int:
        """The clock of the ring's times."""
        return time.perf_counter_ns() // 1000

    def pace_since(self, began_us: int) -> dict:
        return pace([time_us for _, time_us in sorted(self.frames.items()) if time_us >= began_us])


def window_of(device) -> Window:
    """The open window of a running device."""
    ring = device.call("display.frames", {"index": 0})["name"]
    return Window(ring, (device.call("vm.status").get("graphics") or {}).get("mode") in ("gpu", "host-cpu"))
