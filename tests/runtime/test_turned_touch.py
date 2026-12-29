# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The touch check of `tests/spikes/release/signal_checks.py` on a page that turns later than Android's display."""

import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tests" / "spikes" / "release"))

import device_checks  # noqa: E402
import signal_checks  # noqa: E402

SIZES = {False: (1080, 1920), True: (1920, 1080)}
PLACE = [221, 586, 574, 643]  # the same on both pages of the image luz34


class Device:
    """Its page lies wide `late` seconds after the turn and the element comes to rest a second later, from below the
    picture; it opens when the touch lands on it."""

    def __init__(self, clock: list[float], late: float):
        self.clock, self.late, self.turned_at, self.touched = clock, late, None, []

    def since_wide(self) -> float:
        return -1 if self.turned_at is None else self.clock[0] - self.turned_at - self.late

    def call(self, method: str, params: dict | None = None):
        if method == "display.rotate" and params["rotation"] == "landscape":
            self.turned_at = self.clock[0]
        if method == "input.touch":
            self.touched = [(event["x"], event["y"]) for event in params["events"]]
        width, height = SIZES[self.since_wide() >= 0]
        return {"display.rotate": {"turns": 1}, "display.info": {"displays": [{"width": 1080, "height": 1920}]},
                "agent.ui.tree": {"xml": f'<hierarchy><node bounds="[0,0][{width},{height}]">'}}.get(method, {})

    def shell(self, command: str, limit: float = 30) -> str:
        return "mCurrentRotation=ROTATION_90"

    def find_text(self, text: str, limit: float) -> list[int] | None:
        if text != "Connected devices":
            return PLACE if self.touched == [(465, 397)] * 2 else None
        below = round(600 * (1 - self.since_wide())) if 0 <= self.since_wide() < 1 else 0
        return [PLACE[0], PLACE[1] + below, PLACE[2], PLACE[3] + below]

    def screenshot(self, name: str) -> str:
        return name


@pytest.fixture
def clock(monkeypatch):
    now = [0.0]
    time = SimpleNamespace(time=lambda: now[0], sleep=lambda seconds: now.__setitem__(0, now[0] + seconds))
    for module in (device_checks, signal_checks):
        monkeypatch.setattr(module, "time", time)
    return now


@pytest.mark.parametrize("late", [0, 11.3])  # 11.3 s: gate 0 of 27 December, the touch had a negative coordinate
def test_the_touch_waits_until_the_element_rests(clock, late):
    device = Device(clock, late)
    found = signal_checks.turned_touch(device)
    assert all(found["expect"].values()) and device.touched == [(465, 397)] * 2
    assert late + 1 <= found["page_rests_after_s"] <= late + 2


def test_a_page_that_never_turns_fails_without_a_touch(clock):
    device = Device(clock, 1000)
    expect = signal_checks.turned_touch(device)["expect"]
    assert [name for name, held in expect.items() if not held] == ["the page turned", "the element opens"]
    assert not device.touched
