# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Frame ring check (WU-A4-01): a device publishes its scanout into `lfr/1` (crosvm patch 0009).

    python tests/spikes/a4-frames/frame_ring_check.py [--image DIR] [--keep]

Boots a device on `luzvm`, opens the ring named by `display.frames` as a consumer with its own event,
then measures: frames while the screen is still, frames and publish-to-wake latency while swiping,
torn reads, frames on an idle home screen and with the display off; writes the newest frame as PNG
next to the device's logs. A reader in Python (ctypes) on
purpose: it checks the layout of `docs/frames.md` independently of the Rust reader (`luz-frames`).
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import statistics
import struct
import sys
import threading
import time
import zlib
from ctypes import wintypes
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.OpenFileMappingW.restype = wintypes.HANDLE
kernel32.OpenFileMappingW.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.LPCWSTR]
kernel32.MapViewOfFile.restype = ctypes.c_void_p
kernel32.MapViewOfFile.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_size_t]
kernel32.CreateEventW.restype = wintypes.HANDLE
kernel32.CreateEventW.argtypes = [ctypes.c_void_p, wintypes.BOOL, wintypes.BOOL, wintypes.LPCWSTR]
kernel32.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
FILE_MAP_ALL_ACCESS = 0xF001F
HEADER = 4096


class Ring:
    def __init__(self, name: str):
        self.name = name
        self.mapping = kernel32.OpenFileMappingW(FILE_MAP_ALL_ACCESS, False, name)
        if not self.mapping:
            raise OSError(ctypes.get_last_error(), f"no ring {name}")
        self.base = kernel32.MapViewOfFile(self.mapping, FILE_MAP_ALL_ACCESS, 0, 0, 0)
        magic, version, header_size, self.slots = struct.unpack_from("<4sIII", self._bytes(0, 16))
        self.slot_size, self.slot_offset = struct.unpack_from("<QQ", self._bytes(16, 16))
        assert magic == b"LFR1" and version & 0xFFFF == 1 and header_size == HEADER, (magic, version, header_size)
        self.event, self.consumer = None, None

    def _bytes(self, offset: int, size: int) -> bytes:
        return ctypes.string_at(self.base + offset, size)

    def u64(self, offset: int) -> int:
        return ctypes.c_uint64.from_address(self.base + offset).value

    def u32(self, offset: int) -> int:
        return ctypes.c_uint32.from_address(self.base + offset).value

    def register(self) -> int:
        for index in range(8):
            event = kernel32.CreateEventW(None, False, False, f"{self.name}-c{index}")
            # A plain store, not the compare-exchange of the contract: this check is the only consumer.
            target = ctypes.c_uint64.from_address(self.base + 64 + index * 8)
            if target.value == 0:
                target.value = os.getpid()
                self.event, self.consumer = event, index
                return index
            kernel32.CloseHandle(event)
        raise RuntimeError("no free consumer entry")

    def unregister(self) -> None:
        if self.consumer is not None:
            ctypes.c_uint64.from_address(self.base + 64 + self.consumer * 8).value = 0
            kernel32.CloseHandle(self.event)

    def wait(self, timeout_ms: int) -> bool:
        return kernel32.WaitForSingleObject(self.event, timeout_ms) == 0

    @property
    def published(self) -> int:
        return self.u64(40)

    def newest(self) -> tuple[dict, bytes] | None:
        """The newest complete frame (entry, pixels), or None when it was overwritten while read."""
        slot = self.u32(48)
        entry = 128 + slot * 64
        seq = self.u64(entry)
        if seq & 1:
            return None
        frame, time_us, width, height, stride, fmt = struct.unpack_from("<QQIII4s", self._bytes(entry + 8, 32))
        pixels = self._bytes(self.slot_offset + slot * self.slot_size, stride * height)
        if self.u64(entry) != seq:
            return None
        return {"slot": slot, "frame": frame, "time_us": time_us, "width": width, "height": height,
                "stride": stride, "format": fmt.decode()}, pixels


def write_png(path: Path, width: int, height: int, stride: int, pixels: bytes) -> None:
    rows = b"".join(b"\x00" + pixels[y * stride:y * stride + width * 4] for y in range(height))
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b"")
    # XB24: alpha is undefined; make it opaque for viewers.
    path.write_bytes(png)


def opaque(pixels: bytes) -> bytes:
    data = bytearray(pixels)
    data[3::4] = b"\xff" * (len(data) // 4)
    return bytes(data)


def collect(ring: Ring, seconds: float) -> dict:
    """Wakes, frames, latencies (publish → this reader has the pixels), torn reads during `seconds`."""
    end, wakes, frames, torn, latencies, last = time.monotonic() + seconds, 0, [], 0, [], ring.published
    while time.monotonic() < end:
        if not ring.wait(100):
            continue
        wakes += 1
        if ring.published == last:
            continue
        result = ring.newest()
        if result is None:
            torn += 1
            continue
        entry, _ = result
        latencies.append(time.perf_counter_ns() // 1000 - entry["time_us"])
        frames.append(entry["frame"])
        last = entry["frame"]
    span = seconds
    return {"wakes": wakes, "frames_read": len(frames), "fps": round(len(frames) / span, 1),
            "skipped": (frames[-1] - frames[0] + 1 - len(frames)) if frames else 0, "torn": torn,
            "latency_us_median": int(statistics.median(latencies)) if latencies else None,
            "latency_us_max": max(latencies) if latencies else None}


def swipe(device: SpikeDevice, seconds: float, stop: threading.Event) -> None:
    """Horizontal swipes between home screen pages at 120 Hz until `seconds` pass."""
    width, height = 720, 1280
    end = time.monotonic() + seconds
    while time.monotonic() < end and not stop.is_set():
        for direction in (1, -1):
            x0, x1 = (600, 120) if direction > 0 else (120, 600)
            device.client.call("input.touch", {"events": [{"pointer": 0, "action": "down", "x": x0, "y": height // 2}]})
            for step in range(1, 25):
                x = x0 + (x1 - x0) * step // 24
                device.client.call("input.touch", {"events": [{"pointer": 0, "action": "move", "x": x, "y": height // 2}]})
                time.sleep(1 / 120)
            device.client.call("input.touch", {"events": [{"pointer": 0, "action": "up", "x": x1, "y": height // 2}]})
            time.sleep(0.4)
    _ = width


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--image")
    parser.add_argument("--keep", action="store_true", help="keep the device disks")
    args = parser.parse_args()
    report: dict = {}
    with SpikeDevice(args.image, adb_port=6571, name="a4-frames", keep_disks=args.keep) as device:
        report["boot_s"] = device.boot_seconds
        info = device.client.call("display.frames", {"index": 0})
        report["display.frames"] = info
        ring = Ring(info["name"])
        report["consumer"] = ring.register()
        device.shell("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; input keyevent KEYCODE_HOME")
        time.sleep(4)
        report["still_5s"] = collect(ring, 5)
        stop = threading.Event()
        worker = threading.Thread(target=swipe, args=(device, 6, stop))
        worker.start()
        report["swiping_6s"] = collect(ring, 6)
        stop.set()
        worker.join()
        time.sleep(8)
        report["home_idle_10s"] = collect(ring, 10)
        report["surfaceflinger_layers"] = device.shell("dumpsys SurfaceFlinger --list")[:1500]
        device.shell("input keyevent KEYCODE_SLEEP")
        time.sleep(3)
        report["screen_off_5s"] = collect(ring, 5)
        device.shell("input keyevent KEYCODE_WAKEUP")
        time.sleep(1.5)
        result = ring.newest()
        if result:
            entry, pixels = result
            report["newest"] = entry
            shot = device.dir / "frame_ring.png"
            write_png(shot, entry["width"], entry["height"], entry["stride"], opaque(pixels))
            report["png"] = str(shot)
        ring.unregister()
        report["crosvm_ring_log"] = [line for line in (device.dir / "crosvm.log").read_text(
            encoding="utf-8", errors="replace").splitlines() if "frame ring" in line][:4]
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
