# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Counters of gfxstream's guest <-> host command traffic (gfxstream patch 0003, WU-A9-04): synchronous calls per frame.

    python tests/spikes/a9-gfxstream/gfxstream_stats.py --pid <crosvm pid> [--seconds 1] [--count 30]
        [--gfxstream-source <gfxstream checkout, for opcode names>]

gfxstream keeps the counters in the named section `Local\\luzarix-gfxstream-<pid>` of the process that loaded it
(layout: `host/gfxstream/patches/0003-luz-traffic-stats.patch`, `host/luz_stats.h`). A reply is data the host writes
back to a guest that waits for it, so replies per frame = synchronous guest -> host calls per frame (target
≤ 2); a sleep is a render thread that found its ring empty, so the guest's next command must notify the host (a VM
exit). `max_reply_ms` is the longest delay between a command batch and its reply (a host-side stall). Layout 2 adds
replies per command opcode (`top`): which calls are the synchronous ones.
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import re
import sys
import time
from ctypes import wintypes
from pathlib import Path

FIELDS = ("frames", "reads", "replies", "reply_bytes", "sleeps", "slow_replies", "max_reply_us")
MAGIC, VERSIONS = 0x5453474C, (1, 2)
SLOTS, TABLE = 240, 64                        # layout 2: 240 x {opcode u32, reserved u32, replies u64} at offset 64
FILE_MAP_ALL_ACCESS = 0xF001F

_kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
_kernel32.OpenFileMappingW.restype = wintypes.HANDLE
_kernel32.OpenFileMappingW.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.LPCWSTR)
_kernel32.MapViewOfFile.restype = ctypes.c_void_p
_kernel32.MapViewOfFile.argtypes = (wintypes.HANDLE, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_size_t)


class Stats:
    """The counters of one process; raises OSError when the process has no such section."""

    def __init__(self, pid: int):
        self.handle = _kernel32.OpenFileMappingW(FILE_MAP_ALL_ACCESS, False, f"Local\\luzarix-gfxstream-{pid}")
        if not self.handle:
            raise OSError(ctypes.get_last_error(), f"no gfxstream counters in process {pid}")
        self.address = _kernel32.MapViewOfFile(self.handle, FILE_MAP_ALL_ACCESS, 0, 0, 0)
        if not self.address:
            raise OSError(ctypes.get_last_error(), "MapViewOfFile")
        magic = ctypes.c_uint32.from_address(self.address).value
        version = ctypes.c_uint32.from_address(self.address + 4).value
        if magic != MAGIC or version not in VERSIONS:
            raise OSError(0, f"unknown counter layout {magic:#x} v{version}")
        self.pid, self.version = pid, version

    def read(self) -> dict:
        values = {name: ctypes.c_uint64.from_address(self.address + 8 + 8 * index).value
                  for index, name in enumerate(FIELDS)}
        opcodes = {}
        for slot in range(SLOTS if self.version >= 2 else 0):
            at = self.address + TABLE + 16 * slot
            opcode = ctypes.c_uint32.from_address(at).value
            if opcode:
                opcodes[opcode] = ctypes.c_uint64.from_address(at + 8).value
        values["opcodes"] = opcodes
        return values

    def start_window(self) -> dict:
        """The counters now, with the longest reply delay reset so the window gets its own."""
        ctypes.c_uint64.from_address(self.address + 8 + 8 * FIELDS.index("max_reply_us")).value = 0
        return self.read()


def find(pids) -> Stats | None:
    for pid in pids:
        try:
            return Stats(pid)
        except OSError:
            continue
    return None


def opcode_names(source: str | None = None) -> dict:
    """`OP_*` numbers of a gfxstream checkout (`--gfxstream-source` or `$GFXSTREAM_SOURCE`) to names; {} without one."""
    root = source or os.environ.get("GFXSTREAM_SOURCE")
    names = {}
    for header in ("host/vulkan/cereal/common/goldfish_vk_marshaling.h", "host/renderControl_dec/renderControl_opcodes.h"):
        path = Path(root, header) if root else None
        if path and path.is_file():
            for name, number in re.findall(r"#define OP_(\w+)\s+(\d+)", path.read_text(encoding="utf-8", errors="replace")):
                names.setdefault(int(number), name)
    return names


def window(before: dict, after: dict, seconds: float, names: dict | None = None, top: int = 8) -> dict:
    delta = {name: after[name] - before[name] for name in FIELDS if name != "max_reply_us"}
    calls = {opcode: count - before["opcodes"].get(opcode, 0) for opcode, count in after["opcodes"].items()}
    busiest = sorted(((count, opcode) for opcode, count in calls.items() if count), reverse=True)[:top]
    frames = delta["frames"]
    per_frame = (lambda value: round(value / frames, 2) if frames else None)
    return {"frames": frames, "replies": delta["replies"], "replies_per_frame": per_frame(delta["replies"]),
            "sleeps_per_frame": per_frame(delta["sleeps"]), "reads_per_frame": per_frame(delta["reads"]),
            "replies_per_s": round(delta["replies"] / seconds, 1), "sleeps_per_s": round(delta["sleeps"] / seconds, 1),
            "reply_kb": round(delta["reply_bytes"] / 1024, 1), "slow_replies": delta["slow_replies"],
            "max_reply_ms": round(after["max_reply_us"] / 1000, 1),
            "top": [{"op": (names or {}).get(opcode, opcode), "replies": count,
                     "per_frame": per_frame(count)} for count, opcode in busiest]}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--seconds", type=float, default=1)
    parser.add_argument("--count", type=int, default=30)
    parser.add_argument("--gfxstream-source")
    args = parser.parse_args()
    stats, names = Stats(args.pid), opcode_names(args.gfxstream_source)
    for _ in range(args.count):
        before, start = stats.start_window(), time.monotonic()
        time.sleep(args.seconds)
        print(json.dumps(window(before, stats.read(), time.monotonic() - start, names)), flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
