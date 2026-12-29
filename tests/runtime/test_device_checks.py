# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What the checks of `tests/spikes/release/device_checks.py` make of a device's answers."""

import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

pytest.importorskip("PIL")
REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tests" / "spikes" / "release"))

import device_checks  # noqa: E402
import look_checks  # noqa: E402


class Device:
    """Its memory in MiB: at rest, filled, and after the file is gone."""

    def __init__(self, rest: int, filled: int, after: int):
        self.now, self.filled, self.after = rest, filled, after

    def call(self, method: str) -> dict:
        assert method == "vm.stats"
        return {"memory": {"host_resident_mib": self.now}}

    def shell(self, command: str, limit: float = 30) -> str:
        if "umount" in command:
            self.now = self.after
        elif "dd if=/dev/zero" in command:
            self.now = self.filled
        return "virtio_balloon 28672 0"


@pytest.fixture(autouse=True)
def clock(monkeypatch):
    now = [0.0]
    monkeypatch.setattr(device_checks, "time", SimpleNamespace(
        time=lambda: now[0], sleep=lambda seconds: now.__setitem__(0, now[0] + seconds)))


@pytest.mark.parametrize(("rest", "filled", "after"), [
    (3986, 4290, 4031),
    (4053, 4231, 4072),  # 178 taken, 159 given back: gate 0 of 27 December asked for more than was taken
])
def test_memory_that_came_back_passes(rest, filled, after):
    assert all(device_checks.memory(Device(rest, filled, after))["expect"].values())


@pytest.mark.parametrize(("rest", "filled", "after", "wrong"), [
    (3986, 4290, 4100, "came back"),            # 190 of 304
    (4053, 4231, 4231, "came back"),
    (4053, 4120, 4053, "took enough to tell"),  # the counter's own noise would pass
])
def test_memory_that_stays_away_fails(rest, filled, after, wrong):
    expect = device_checks.memory(Device(rest, filled, after))["expect"]
    assert [name for name, held in expect.items() if not held] == [wrong]


def home(*rows: list[int], width: int = 720) -> str:
    """The tree of a home screen: a clock over rows of icons, each at its place from the left, and the page behind them."""
    def node(left: int, top: int, right: int, bottom: int, inside: str = "", **said: str) -> str:
        words = {"package": "com.android.launcher3", "clickable": "true", "bounds": f"[{left},{top}][{right},{bottom}]", **said}
        return f"<node {' '.join(f'{name}=\"{word}\"' for name, word in words.items())}>{inside}</node>"
    icons = "".join(node(x - 50, 800 + 200 * number, x + 50, 950 + 200 * number, text="App")
                    for number, row in enumerate(rows) for x in row)
    clock = node(0, 100, width, 400, node(200, 200, 500, 300, text="10:23", clickable="false", package="com.luzarix.look"))
    return f"<hierarchy>{node(0, 0, width, 1280, clock + icons, **{'content-desc': 'Home'})}</hierarchy>"


@pytest.mark.parametrize("rows, good", [
    (([102, 274, 446, 618], [102, 274, 446, 618]), True),
    (([102, 274, 618], [102, 274, 446, 618]), False),           # a gap
    (([274, 446], [102, 274, 446, 618]), False),                # even, but the upper row is not full
    (([102, 274, 446], [102, 274, 446]), False),                # nothing at the right
    (([102, 274, 446, 618],), False),
    ((), False),
])
def test_the_home_screen_is_two_full_rows(rows, good):
    seen = look_checks.home_rows(home(*rows))
    assert list(seen.values()) == [list(row) for row in rows]
    assert look_checks.even(seen, 720) is good
