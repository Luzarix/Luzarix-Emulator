# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What a device takes of the computer, and what Android says about its own frames."""

from __future__ import annotations

import contextlib
import csv
import ctypes
import io
import re
import statistics
import subprocess
import tempfile
import time
from datetime import datetime
from pathlib import Path

import psutil

from block_check import HIDDEN

MIB = 1 << 20
DIGITS = "0123456789"
ADAPTER = r"\GPU Adapter Memory(*)\Dedicated Usage"
ENGINES = r"\GPU Engine(*engtype_3D)\Utilization Percentage"
GFXINFO = {"frames": r"Total frames rendered: (\d+)", "janky_percent": r"Janky frames: \d+ \(([\d.]+)%\)",
           "p50_ms": r"50th percentile: (\d+)ms", "p90_ms": r"90th percentile: (\d+)ms",
           "p95_ms": r"95th percentile: (\d+)ms", "p99_ms": r"99th percentile: (\d+)ms"}


def gfxinfo(text: str) -> dict:
    """Frame times and jank from `dumpsys gfxinfo PACKAGE`."""
    found = {name: re.search(pattern, text) for name, pattern in GFXINFO.items()}
    return {name: float(match[1]) for name, match in found.items() if match}


def guest_ticks(text: str) -> tuple[int, int] | None:
    """Busy and all ticks of the guest's processors from its `/proc/stat`; ADB may print a message of its own first."""
    line = next((line for line in text.splitlines() if line.startswith("cpu ")), None)
    if line is None:
        return None
    ticks = [int(word) for word in line.split()[1:9]]       # guest time is part of `user`
    return sum(ticks) - ticks[3] - ticks[4], sum(ticks)


def guest_busy(before: str, after: str, processors: int) -> float | None:
    """Processors the guest was busy with between two copies of its `/proc/stat`, by its own clock: on a full computer it
    counts the time it waited for the host as well."""
    first, last = guest_ticks(before), guest_ticks(after)
    if first is None or last is None or last[1] <= first[1]:
        return None
    return round((last[0] - first[0]) / (last[1] - first[1]) * processors, 3)


def used_between(before: dict, after: dict) -> dict[str, float]:
    """Processor seconds by program between two looks at `{(id, created): (program, seconds)}`. A process that began in
    between counts whole; what one that ended used after the first look is not known and not counted."""
    found: dict[str, float] = {}
    for process, (name, seconds) in after.items():
        found[name] = found.get(name, 0.0) + max(0.0, seconds - before.get(process, (name, 0.0))[1])
    return found


class HostMeter:
    """Processor time of a device's processes and of the service, by program, in processors. The time of the guest's own
    processors is in it: they are threads of `crosvm`. So `device` is all a device costs; the guest's own figure is a part of
    it, never to be added."""

    def __init__(self, bench, info: dict):
        self.members = lambda: [*bench.processes(info), psutil.Process(bench.process.pid)]
        self.before, self.began = self.look(), time.monotonic()

    def look(self) -> dict:
        found = {}
        for process in self.members():
            with contextlib.suppress(psutil.Error):
                times = process.cpu_times()
                found[process.pid, process.create_time()] = (Path(process.name()).stem, times.user + times.system)
        return found

    def read(self) -> dict:
        after, seconds = self.look(), time.monotonic() - self.began
        used = {name: round(value / seconds, 4) for name, value in used_between(self.before, after).items()}
        return {"seconds": round(seconds, 1), "by_program": used, "ended_meanwhile": len(self.before.keys() - after.keys()),
                "device": round(sum(value for name, value in used.items() if name != "luzd"), 4)}


def memory_of(processes: list[psutil.Process]) -> dict:
    """MiB: the working sets together, as the service counts them, and what no other process has a part of."""
    resident = private = committed = 0
    for process in processes:
        try:
            seen = process.memory_full_info()
        except psutil.Error:
            continue
        resident, private, committed = resident + seen.rss, private + seen.uss, committed + seen.private
    return {"working_set_mib": resident // MIB, "private_working_set_mib": private // MIB, "committed_mib": committed // MIB}


def counters(names: list[str], samples: int) -> subprocess.Popen:
    return subprocess.Popen(["typeperf", *names, "-si", "1", "-sc", str(samples)], stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL, text=True, creationflags=HIDDEN)


def rows_of(text: str) -> tuple[list[str], list[list[float | None]]]:
    """The names and the samples of `typeperf`."""
    rows = [row for row in csv.reader(io.StringIO(text)) if len(row) > 1 and row[0][:1] in "(" + DIGITS]

    def number(word: str) -> float | None:
        try:
            return float(word)
        except ValueError:
            return None

    return (rows[0][1:], [[number(word) for word in row[1:]] for row in rows[1:]]) if rows else ([], [])


def adapter_mib(samples: int = 5) -> float:
    """Video memory in use on the busiest graphics card, by all programs: the counter of a single process counts shared
    textures many times."""
    _, rows = rows_of(counters([ADAPTER], samples).communicate(timeout=180)[0])
    used = [max(value for value in row if value is not None) for row in rows if any(value is not None for value in row)]
    if not used:
        raise RuntimeError("Windows gives no video memory counter")
    return round(statistics.median(used) / MIB, 1)


def moment(word: str) -> float:
    """Seconds of the clock from the time `typeperf` writes before a sample."""
    try:
        return datetime.strptime(word, "%m/%d/%Y %H:%M:%S.%f").timestamp()
    except ValueError:
        return 0.0


def engine_load(text: str, pids: set[int], began: float, ended: float) -> dict:
    """The 3D load of the processes in percent, from the samples between two moments: on a busy computer `typeperf` begins
    late, and what it sees after the work is rest."""
    names, rows = rows_of(text)
    ids = {f"pid_{pid}_" for pid in pids}
    own = [index for index, name in enumerate(names) if any(word in name for word in ids)]
    times = [moment(row[0]) for row in csv.reader(io.StringIO(text)) if len(row) > 1 and row[0][:1] in DIGITS]
    loads = [sum(row[index] or 0.0 for index in own if index < len(row)) for at, row in zip(times, rows) if began <= at <= ended]
    if not own or not loads:
        return {"samples": 0}
    return {"samples": len(loads), "mean_percent": round(statistics.mean(loads), 1), "highest_percent": round(max(loads), 1)}


class GraphicsLoad:
    """The 3D load the processes put on the graphics card while something else runs."""

    def __init__(self):
        self.began, self.output = time.time(), tempfile.TemporaryFile("w+", encoding="utf-8", errors="replace")
        self.process = subprocess.Popen(["typeperf", ENGINES, "-si", "1"], stdout=self.output, stderr=subprocess.DEVNULL,
                                        stdin=subprocess.DEVNULL, creationflags=HIDDEN)

    def read(self, processes: list[psutil.Process]) -> dict:
        ended = time.time()
        time.sleep(2)               # the last sample is written after its time
        self.process.kill()
        self.process.wait(30)
        self.output.seek(0)
        text = self.output.read()
        self.output.close()
        return engine_load(text, {process.pid for process in processes}, self.began, ended)


def on_disk_mib(folder: Path) -> dict[str, int]:
    """What the files of a folder take on the disk: holes of a sparse file take nothing."""
    read = ctypes.WinDLL("kernel32", use_last_error=True).GetCompressedFileSizeW
    read.argtypes, read.restype = [ctypes.c_wchar_p, ctypes.POINTER(ctypes.c_ulong)], ctypes.c_ulong
    sizes: dict[str, int] = {}
    for file in folder.rglob("*"):
        high = ctypes.c_ulong(0)
        ctypes.set_last_error(0)
        if file.is_file():
            low = read(str(file), ctypes.byref(high))
            if low == 0xFFFFFFFF and ctypes.get_last_error():
                continue            # gone since it was listed
            sizes[file.name] = sizes.get(file.name, 0) + (high.value << 32) + low
    whole = sum(sizes.values())
    return {"all": whole // MIB, **{name.replace(".", "_"): size // MIB for name, size in sizes.items() if size >= 64 * MIB}}


def crashes(device) -> dict:
    events = device.shell("logcat -b events -d")
    return {"anr": events.count("am_anr"), "crash": events.count("am_crash")}
