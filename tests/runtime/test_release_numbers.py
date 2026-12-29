# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The calculations of `tests/spikes/release/release_numbers.py`: the load rule, medians, going on after a break."""

import json
import sys
import time
from datetime import datetime
from pathlib import Path
from types import SimpleNamespace

import pytest

if sys.platform != "win32":
    pytest.skip("the measurements read Windows' own counters", allow_module_level=True)
pytest.importorskip("psutil")
pytest.importorskip("PIL")
REPO = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(REPO / "tests" / "spikes" / "release"), str(REPO / "clients" / "python")]

import numbers_costs as costs  # noqa: E402
import numbers_load as load  # noqa: E402
import numbers_parts as parts  # noqa: E402
import numbers_pictures as pictures  # noqa: E402
import numbers_records as records  # noqa: E402
import numbers_stream as streams  # noqa: E402
import numbers_troubles as android  # noqa: E402
import numbers_window as window  # noqa: E402
import release_numbers  # noqa: E402
from numbers_load import Load  # noqa: E402
from numbers_plan import HEADLINES, PARTS, SHORT, Waits  # noqa: E402

ABOUT = {"image": "a", "trial": False}


def test_nothing_begins_at_the_limit():
    assert load.quiet([39.9, 12.0, 0.0])
    assert not load.quiet([12.0, 40.0, 5.0])        # one of the three is enough
    assert not load.quiet([])


def test_a_measurement_waits_for_a_quiet_computer_but_not_for_ever():
    now, seen = [0.0], iter([[80.0], [50.0], [20.0], [10.0]])

    def sample():
        now[0] += 30
        return next(seen)

    assert load.wait_quiet(10, sample=sample, clock=lambda: now[0]) == [20.0]
    busy = [0]

    def always_busy():
        now[0] += 30
        busy[0] += 1
        return [90.0]

    assert load.wait_quiet(2, sample=always_busy, clock=lambda: now[0]) == [90.0] and busy[0] == 4


def test_only_others_spoil_a_measurement():
    booting = [Load(2, 90, 85)] * 20
    assert load.disturbed_seconds(booting) == 0
    build = [Load(2, 20, 10)] * 10 + [Load(2, 95, 15)] * 8 + [Load(2, 20, 10)] * 10
    assert 16 <= load.disturbed_seconds(build) <= 24
    moment = [Load(2, 20, 10)] * 10 + [Load(2, 100, 10)] + [Load(2, 20, 10)] * 10
    assert load.disturbed_seconds(moment) == 0      # shorter than the span
    assert load.disturbed_seconds([]) == 0


def test_what_the_kernel_does_for_a_device_is_no_disturbance():
    copying = [Load(2, 76, 4, 52)] * 6              # a new device on an encrypted disk, 27 December 2026
    assert load.disturbed_seconds(copying) == 0
    assert load.disturbed_seconds([Load(2, 95, 4, 40)] * 6) == 12      # a build beside it still is


def test_a_watch_tells_the_kernel_from_the_others():
    watch = load.LoadWatch(lambda: 0.0, period=0.05)
    time.sleep(0.4)
    seen = watch.end()
    assert load.kernel_seconds() > 0
    assert {"mean", "ours_mean", "kernel_mean", "others_mean", "highest", "others_highest", "disturbed_s"} == set(seen)


def test_a_process_that_ended_keeps_its_time():
    class Process:
        def __init__(self, pid, used):
            self.pid, self.used = pid, used

        def cpu_times(self):
            return SimpleNamespace(user=self.used, system=0.0)

        def create_time(self):
            return 1.0

    members = [Process(4, 2.0), Process(8, 3.0)]
    family = load.Family(lambda: members)
    assert family.seconds() == 5.0
    del members[1]
    members[0].used = 4.0
    assert family.seconds() == 7.0


def put(kept, key, state, **found):
    kept.put(key, {"state": state, "found": found})


def test_median_and_range_are_taken_over_the_rounds_that_count(tmp_path):
    kept = records.Records(tmp_path, ABOUT)
    for key, value in (("boot-1", 30), ("boot-2", 50), ("boot-3", 31)):
        put(kept, key, records.DONE, first={"boot_ms": value, "stages": [1, 2], "whole": True})
    put(kept, "boot-4", records.DISTURBED, first={"boot_ms": 900})
    put(kept, "scroll_on_processor-1", records.DONE, p95=8.5)
    summary = kept.summary()
    assert summary["boot"] == {"first.boot_ms": {"median": 31, "lowest": 30, "highest": 50, "runs": 3}}
    assert summary["scroll_on_processor"]["p95"]["median"] == 8.5


def test_after_a_break_only_what_is_missing_is_measured(tmp_path):
    keys = ["boot-1", "boot-2", "idle-1", "video-1", "size-1", "size-2"]
    kept = records.Records(tmp_path, ABOUT)
    put(kept, "boot-1", records.DONE)
    put(kept, "boot-2", records.DISTURBED)
    put(kept, "idle-1", records.FAILED)
    records.Records(tmp_path, {"image": "another", "trial": False}).put("video-1", {"state": records.DONE})
    kept.path("size-1").write_text('{"about": {"image"', encoding="utf-8")      # the power went away over it
    again = records.Records(tmp_path, ABOUT)
    assert again.missing(keys) == ["boot-2", "idle-1", "video-1", "size-1", "size-2"]
    put(again, "boot-2", records.DONE)
    assert again.missing(keys)[0] == "idle-1"
    assert json.loads((tmp_path / "earlier" / "boot-2.1.json").read_text(encoding="utf-8"))["state"] == records.DISTURBED


def test_a_part_that_fails_stops_nothing_and_is_tried_again(tmp_path, monkeypatch):
    kept, tried = records.Records(tmp_path / "results", ABOUT), []
    answers = {"boot-1": [records.DONE], "idle-1": [records.FAILED, records.DONE], "size-1": [records.SKIPPED] * 2}

    def measure(options, key):
        tried.append(key)
        return {"state": answers[key].pop(0), "load": {}, "found": {}}

    monkeypatch.setattr(release_numbers, "measure", measure)
    options = SimpleNamespace(until=None, passes=2, disk="a disk", keys=["boot-1", "idle-1", "size-1"], work=tmp_path)
    release_numbers.run_all(options, kept)
    assert tried == ["boot-1", "idle-1", "size-1", "idle-1", "size-1"]
    assert set(json.loads((tmp_path / "numbers.json").read_text(encoding="utf-8"))["results"]) == {"boot-1", "idle-1", "size-1"}


def test_attempts_before_the_kept_one_are_told(tmp_path, capsys):
    kept = records.Records(tmp_path, ABOUT)
    records.Records(tmp_path, {"image": "another", "trial": False}).put("video-1", {"state": records.FAILED, "error": "not ours"})
    kept.put("video-1", {"state": records.FAILED, "error": "no ADB", "found": {}})
    put(kept, "video-1", records.DISTURBED)
    put(kept, "video-1", records.DONE)
    assert [seen["state"] for seen in kept.attempts("video-1")] == [records.FAILED, records.DISTURBED]
    put(kept, "stability-1", records.DONE, check={"passed": False, "failed_by": [{"kind": "anr"}]})
    release_numbers.show(kept)
    said = capsys.readouterr().out
    assert "video-1 done after 2 more: failed no ADB; disturbed" in said
    assert "stability-1 DID NOT PASS" in said and "anr" in said


def test_when_the_launcher_was_there_from_androids_log():
    lines = ["--------- beginning of events", "   232.379   839   871 I boot_progress_enable_screen: 231997",
             "   239.187   839   871 I wm_boot_animation_done: 238805",
             "   271.902   839   868 I wm_activity_launch_time: [0,225298015,com.android.launcher3/.uioverrides.QuickstepLauncher,20511]",
             "   300.000   839   868 I wm_activity_launch_time: [0,225298015,com.android.launcher3/.uioverrides.QuickstepLauncher,90]"]
    assert parts.launcher_ms(4104, lines) == 4104 + 231997 + 39523
    assert parts.launcher_ms(4104, lines[:3]) is None       # not yet: never a zero
    assert parts.launcher_ms(4104, []) is None


def test_a_black_screen_is_not_a_dark_wallpaper():
    starting, black, home = 12.0, 0.4, 30.2
    assert parts.dark_seconds([[0.0, starting], [0.5, starting], [1.0, home]]) == 0
    assert parts.dark_seconds([[0.0, starting], [0.5, black], [1.0, black], [1.6, home], [2.0, home]]) == 1.1
    assert parts.dark_seconds([[0.0, black]]) == 0


def test_what_the_player_of_videos_says():
    opened = "codec c2.luzarix.avc.decoder open_ms 22\r\nformat {width=1920, height=1080}\r\n"
    whole = "fed 600 shown 600 out_of_order 0 most_inside 12 first_ms 31 seconds 2.50 fps 240.0 images 590 luma \r\n"
    assert pictures.player_says(opened + whole) == {
        "codec": ["c2.luzarix.avc.decoder"], "open_ms": 22, "first_ms": 31, "shown": 600, "out_of_order": 0, "seconds": 2.5, "per_second": 240.0}
    slow = pictures.player_says(opened + "STALLED fed 290 shown 268\r\n")
    assert (slow["shown"], slow["per_second"], slow["given_up_after_s"]) == (268, 4.5, 60)
    assert pictures.player_says(opened + "STALLED fed 12 shown 0\r\n") is None
    assert pictures.player_says("java.lang.IllegalArgumentException") is None


ABORTED = "12-24 18:10:26.723   761   800 F libc    : Fatal signal 6 (SIGABRT), code -1 (SI_QUEUE) in tid 800 (Boot), pid 761 (bootanimation)\n"


def test_troubles_of_one_boot_are_those_written_during_it(tmp_path):
    log = tmp_path / android.LOG
    log.write_bytes(ABORTED.encode() * 2)
    place = android.LogPlace(tmp_path)
    assert place.text() == ""
    with open(log, "ab") as more:
        more.write(b"12-24 18:12:01.000   839   900 I am_anr  : [0,1575,com.android.phone,552091197,failed to complete startup]\n")
    log.rename(tmp_path / android.LOG_BEFORE)       # full
    log.write_bytes(ABORTED.encode())
    found = android.troubles(place.text(), [{"kind": "anr", "process": "com.android.phone", "count": 2},
                                            {"kind": "low_memory", "process": "system", "count": 1}])
    assert found == {"anr": {"com.android.phone": 2}, "native_crash": {"bootanimation": 1}, "low_memory": {"system": 1}}
    assert android.troubles("", []) == {}


def test_troubles_are_counted_over_all_boots_also_of_what_failed(tmp_path):
    kept, aborted = records.Records(tmp_path, ABOUT), {"native_crash": {"bootanimation": 1}}
    put(kept, "boot-1", records.FAILED, android_boots=[{"troubles": aborted}])
    put(kept, "boot-1", records.DONE, android_boots=[{"troubles": aborted}, {"troubles": {}}])
    put(kept, "idle-1", records.DONE, android_boots=[{"troubles": android.together(aborted, {"anr": {"com.android.phone": 2}})}])
    put(kept, "size-1", records.SKIPPED)
    assert android.over_boots(kept.android_boots()) == {"boots": 4, "with_trouble": 3, "seen": {
        "native_crash bootanimation": {"boots": 3, "times": 3}, "anr com.android.phone": {"boots": 1, "times": 2}}}


def test_until_is_the_next_time_the_clock_shows_it():
    evening = datetime(2026, 12, 24, 22, 10)
    assert release_numbers.ends_at("07:30", evening) == datetime(2026, 12, 25, 7, 30)
    assert release_numbers.ends_at("23:00", evening) == datetime(2026, 12, 24, 23, 0)
    assert release_numbers.ends_at(None, evening) is None


def test_processors_of_the_guest_from_two_copies_of_its_ticks():
    before = "* daemon started *\ncpu  100 0 100 800 0 0 0 0 0 0\ncpu0 1 2 3 4"
    after = "cpu  200 0 200 1500 100 0 0 0 0 0\n"
    assert costs.guest_busy(before, after, 2) == 0.4        # waiting for the disk is not busy
    assert costs.guest_busy("error: closed", after, 2) is None
    assert costs.guest_busy(before, before, 2) is None


def test_frame_times_of_android():
    text = "Total frames rendered: 957\nJanky frames: 4 (0.42%)\n50th percentile: 5ms\n95th percentile: 9ms\n"
    assert costs.gfxinfo(text) == {"frames": 957, "janky_percent": 0.42, "p50_ms": 5, "p95_ms": 9}
    assert costs.gfxinfo("No process found") == {}


def test_samples_of_windows_counters():
    names, rows = costs.rows_of('\n"(PDH-CSV 4.0)","a","b"\n"12:00","1.5"," "\n"12:01","2","3"\nExiting, please wait...\n')
    assert names == ["a", "b"] and rows == [[1.5, None], [2.0, 3.0]]


def test_only_samples_taken_during_the_work_count():
    head = '"(PDH-CSV 4.0)","x(pid_40_luid_1_eng_0_engtype_3D)","x(pid_400_luid_1_eng_0_engtype_3D)"\n'
    rows = [(1, 30, 9), (2, 10, 9), (3, 20, 9), (9, 0, 9)]
    text = head + "".join(f'"12/24/2026 19:03:0{at}.500","{own}","{other}"\n' for at, own, other in rows)
    began = costs.moment("12/24/2026 19:03:02.000")
    assert costs.engine_load(text, {40}, began, began + 3) == {"samples": 2, "mean_percent": 15.0, "highest_percent": 20.0}
    assert costs.engine_load(text, {77}, began, began + 3) == {"samples": 0}
    assert costs.engine_load(text, {40}, began + 60, began + 90) == {"samples": 0}


def test_processes_that_begin_and_end_during_a_look():
    before = {(4, 1.0): ("crosvm", 10.0), (8, 1.0): ("luzvm", 5.0)}
    after = {(4, 1.0): ("crosvm", 12.0), (8, 9.0): ("luzvm", 0.5), (12, 9.0): ("crosvm", 1.0)}
    assert costs.used_between(before, after) == {"crosvm": 3.0, "luzvm": 0.5}


def test_rests_between_movements_do_not_lower_the_rate():
    drag = [step * 8333 for step in range(60)]
    second = [drag[-1] + 400_000 + step * 8333 for step in range(60)]
    seen = window.pace(drag + second)
    assert seen["frames"] == 120 and seen["per_second"] == 120.0 and seen["late_percent"] == 0
    assert window.pace([0, 8333]) == {"frames": 2}


def test_the_end_of_the_stream_before_is_not_taken_for_this_one():
    class Client:
        events = [("stream.state", {"id": "s1", "state": "ended", "reason": "stopped"}), None, ("device.state", {}),
                  ("stream.state", {"id": "s2", "state": "connecting"}), ("stream.state", {"id": "s2", "state": "live"}),
                  ("stream.state", {"id": "s2", "state": "ended", "reason": "server"})]

        def next_event(self, _):
            return self.events.pop(0)

    client = Client()
    assert streams.wait_live(client, "s2")["state"] == "live"
    with pytest.raises(RuntimeError, match="server"):
        streams.wait_live(client, "s2")


def test_the_plan_is_whole():
    assert set(HEADLINES) <= set(PARTS)
    assert all(part.rounds >= 1 and part.minutes > 0 for part in PARTS.values())
    assert SHORT.idle_for < Waits().idle_for == 300 == Waits().idle_from
    assert SHORT.short_for > 200, "at rest 120 + 10 s after the boot, asked for its file cache 60 s later"
