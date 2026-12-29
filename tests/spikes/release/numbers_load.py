# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""How busy the computer is, before a measurement and during it, and how much of that is ours.

The kernel's own process, `System`, is counted apart: it writes the 2.4 GB of a new device's disk, on an encrypted volume with
several processors for ten seconds and more. That is a cost of the device, not a disturbance; what other programs make the kernel
do cannot be told from it, but they show themselves."""

from __future__ import annotations

import threading
import time
from dataclasses import dataclass
from typing import Callable

import psutil

START_BELOW = 40.0          # percent of all processors: nothing that measures time begins above it
REPEAT_ABOVE = 60.0         # a load above it that others make spoils a measurement
SPAN_S = 10.0
KERNEL_PID = 4             # `System`


@dataclass(frozen=True)
class Load:
    """The mean over `seconds`, in percent of all processors."""

    seconds: float
    total: float
    ours: float = 0.0
    kernel: float = 0.0

    @property
    def others(self) -> float:
        return max(0.0, self.total - self.ours - self.kernel)


def quiet(loads: list[float], below: float = START_BELOW) -> bool:
    return bool(loads) and max(loads) < below


def disturbed_seconds(loads: list[Load], above: float = REPEAT_ABOVE, others_from: float = START_BELOW,
                      span: float = SPAN_S) -> float:
    """Seconds in which the computer was above `above` because of others: over `span` seconds they alone took what forbids a
    start. A device that boots takes several processors itself, and so does the kernel for it; that is no disturbance."""
    spoiled: set[int] = set()
    for first in range(len(loads)):
        seconds = total = others = 0.0
        for last in range(first, len(loads)):
            load = loads[last]
            seconds += load.seconds
            total += load.total * load.seconds
            others += load.others * load.seconds
            if seconds >= span:
                if total / seconds > above and others / seconds >= others_from:
                    spoiled.update(range(first, last + 1))
                break
    return round(sum(loads[index].seconds for index in spoiled), 1)


class Processor:
    """The load between two questions."""

    def __init__(self):
        self.last = self._read()

    @staticmethod
    def _read() -> tuple[float, float]:
        times = psutil.cpu_times()
        return times.user + times.system, times.user + times.system + times.idle

    def percent(self) -> float:
        before, self.last = self.last, self._read()
        busy, total = self.last[0] - before[0], self.last[1] - before[1]
        return round(100 * busy / total, 1) if total > 0 else 0.0


def loads_before(count: int = 3, apart: float = 10.0) -> list[float]:
    """The mean loads of `count` stretches of `apart` seconds."""
    processor, found = Processor(), []
    for _ in range(count):
        time.sleep(apart)
        found.append(processor.percent())
    return found


def wait_quiet(minutes: float, below: float = START_BELOW, sample: Callable[[], list[float]] = loads_before,
               clock: Callable[[], float] = time.monotonic) -> list[float]:
    """The first quiet loads, or the last ones when it did not get quiet in time."""
    ends = clock() + minutes * 60
    while True:
        loads = sample()
        if quiet(loads, below) or clock() >= ends:
            return loads


class Family:
    """The processor time of processes that come and go; one that ended keeps what it used."""

    def __init__(self, members: Callable[[], list[psutil.Process]]):
        self.members, self.used = members, {}

    def seconds(self) -> float:
        for process in self.members():
            try:
                times = process.cpu_times()
                self.used[process.pid, process.create_time()] = times.user + times.system
            except psutil.Error:
                continue
        return sum(self.used.values())


def kernel_seconds() -> float:
    return Family(lambda: [psutil.Process(KERNEL_PID)]).seconds()


class LoadWatch(threading.Thread):
    """Samples the load during a measurement. `ours`, `kernel`: processor seconds of our processes and of `System` so far."""

    def __init__(self, ours: Callable[[], float], kernel: Callable[[], float] = kernel_seconds, period: float = 2.0):
        super().__init__(name="load", daemon=True)
        self.ours, self.kernel, self.period, self.loads, self.ending = ours, kernel, period, [], threading.Event()
        self.start()

    def run(self) -> None:
        processor, processors = Processor(), psutil.cpu_count() or 1
        before, began = (self.ours(), self.kernel()), time.monotonic()
        while not self.ending.wait(self.period):
            now, used, total = time.monotonic(), (self.ours(), self.kernel()), processor.percent()
            seconds = now - began
            ours, kernel = (round(100 * (new - old) / seconds / processors, 1) for new, old in zip(used, before))
            self.loads.append(Load(round(seconds, 2), total, ours, kernel))
            before, began = used, now

    def end(self) -> dict:
        self.ending.set()
        self.join(30)
        seconds = sum(load.seconds for load in self.loads)
        if not seconds:
            return {}

        def mean(of: Callable[[Load], float]) -> float:
            return round(sum(of(load) * load.seconds for load in self.loads) / seconds, 1)

        return {"mean": mean(lambda load: load.total), "ours_mean": mean(lambda load: load.ours),
                "kernel_mean": mean(lambda load: load.kernel), "others_mean": mean(lambda load: load.others),
                "highest": max(load.total for load in self.loads),
                "others_highest": round(max(load.others for load in self.loads), 1),
                "disturbed_s": disturbed_seconds(self.loads)}
