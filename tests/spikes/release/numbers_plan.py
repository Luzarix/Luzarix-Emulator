# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What `release_numbers.py` measures: the parts in their order, how often, how long each may take and waits, and the numbers
that are printed at the end."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Callable

import numbers_parts as parts
import numbers_pictures as pictures
import numbers_stream


@dataclass(frozen=True)
class Part:
    run: Callable
    rounds: int
    minutes: float                  # the limit on a quiet computer, far above what it takes
    timed: bool = True              # other programs spoil it
    service: bool = True
    memory_mib: int = 2048
    environment: dict[str, str] = field(default_factory=dict)      # of the service and its devices, for this part only


PARTS = {
    "boot": Part(parts.boot, 3, 25),
    "idle": Part(parts.idle, 3, 25),
    # The limit below which a computer counts as short of memory, above what any has: every one is short then.
    "idle_when_short": Part(parts.idle_when_short, 2, 25, timed=False, environment={"LUZ_LOW_MEMORY_MIB": "100000000"}),
    "scroll": Part(pictures.scroll, 3, 15),
    "scroll_on_processor": Part(pictures.scroll_on_processor, 3, 15),
    "rates": Part(pictures.rates, 1, 20, memory_mib=4096),
    "suspend": Part(parts.suspend, 3, 15),
    "video": Part(pictures.video, 3, 20),
    "video_watched": Part(pictures.video_watched, 3, 20),
    "stream": Part(numbers_stream.stream, 1, 15),
    "size": Part(parts.size, 1, 30, timed=False, memory_mib=4096),
    "animation": Part(parts.animation, 1, 40),
    "reserve": Part(parts.reserve, 1, 5, timed=False, service=False, memory_mib=0),
    "stability": Part(parts.stability, 1, 100, timed=False, memory_mib=4096),
}


@dataclass(frozen=True)
class Waits:
    """Seconds, where nothing else is said."""

    settled: float = 60
    idle_from: float = 300          # after the boot
    idle_for: float = 300
    short_for: float = 300          # after the boot; the cache is asked for 190 s after it (power.rs, memory.rs)
    work: int = 45
    swipes: int = 12
    drags: int = 6
    after_boot: float = 12
    starts: int = 3
    aged: float = 600
    fill_mib: int = 3000
    stream: float = 30
    reserve: float = 120
    stability_min: float = 30


SHORT = Waits(settled=10, idle_from=40, idle_for=20, short_for=230, work=20, swipes=4, drags=2, after_boot=6, starts=1, aged=60,
              fill_mib=300, stream=10, reserve=10, stability_min=1)

HEADLINES = {
    "boot": ("first.boot_ms", "first.wall_s", "second.boot_ms", "from_prepared.boot_ms", "from_prepared.create_s"),
    "idle": ("host.percent_of_one_core", "guest.busy", "method.host", "method.others", "memory_at_first.working_set_mib", "memory_at_first.private_working_set_mib"),
    "idle_when_short": ("before.working_set_mib", "before.private_working_set_mib", "after.working_set_mib",
                        "after.private_working_set_mib"),
    "scroll": tuple(f"{app}.{name}" for app in ("settings", "app_list") for name in (
        "android.p50_ms", "android.p95_ms", "android.janky_percent", "guest_busy", "host.device")),
    "scroll_on_processor": ("settings.android.p95_ms", "settings.android.janky_percent", "settings.guest_busy", "settings.host.device"),
    "rates": tuple(f"hz_{hz}.{how}.window.per_second" for hz in (90, 120) for how in ("flicked", "dragged")),
    "suspend": ("suspend_s", "go_on.ready_ms", "go_on.wall_s"),
    "video": tuple(f"{name}.{maker}.{what}" for name in pictures.VIDEOS for maker in pictures.MAKERS
                   for what in ("open_ms", "per_second", "shown")),
    "video_watched": tuple(f"{name}_{pace}.{maker}.{what}" for name in pictures.VIDEOS for pace in pictures.PACES
                           for maker in pictures.MAKERS for what in ("host.device", "guest_busy", "per_second", "late")),
    "stream": tuple(f"{codec}.{what}" for codec in ("h264", "hevc", "av1") for what in (
        "service_percent_of_one_core", "latency_p50_ms", "latency_p95_ms")),
    "size": ("after_boot.disk_mib.all", "later.disk_mib.all", "video_memory_mib.most",
             "video_memory_after_mib.changed_by_others", "full.beyond_the_guest_mib"),
    "animation": tuple(f"{how}.{what}.median" for how in ("with", "without") for what in ("boot_ms", "launcher_ms", "dark_s")),
    "reserve": ("memory_mib.taken_median", "processors.taken_median", "processors.taken_95_percent", "video_memory_mib"),
    "stability": ("check.scenario_rounds", "check.boot_ms"),
}
