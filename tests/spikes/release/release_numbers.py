# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The numbers of a release pair (image + runtime pack), measured through the service on a quiet computer.

    python tests/spikes/release/release_numbers.py --programs FOLDER --pack FOLDER --images FOLDER --image ID --work FOLDER
        --player check.jar --videos FOLDER --mediamtx EXE [--only boot,idle] [--until 07:30]
    python tests/spikes/release/release_numbers.py … --any-load --short      # tries the script; such results never count
    python tests/spikes/release/release_numbers.py … --summary               # medians of what is there

Every measurement is a process of its own with a time limit and writes its result at once, `<work>/results/<part>-<round>.json`
(all together: `<work>/numbers.json`), with the date and the load of the computer before and during it. The same command
goes on after a break with what is missing. Nothing begins at a load of 40 % or more; a measurement during which others brought
the computer above 60 % is made again, not averaged; one that failed is noted, its logs lie in `<work>/failed`, and the rest goes on.
Own `luzd`, data folder, ADB server and ports; no window opens, devices are silent.
"""

from __future__ import annotations

import argparse
import contextlib
import ctypes
import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
import time
import traceback
from datetime import datetime, timedelta
from pathlib import Path
from types import SimpleNamespace

import psutil

import block_check
from numbers_device import Bench, end_ours
from numbers_load import START_BELOW, Family, LoadWatch, loads_before, quiet, wait_quiet
from numbers_plan import HEADLINES, PARTS, SHORT, Part, Waits
from numbers_records import DISTURBED, DONE, FAILED, SKIPPED, Records, part_of, read_json, write_json
from numbers_troubles import over_boots

STAY_AWAKE, LET_SLEEP = 0x80000001, 0x80000000
LEAST_DISK_GIB = 12         # before each measurement; the most seen in the data folder was 5.7


def read_options() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("--programs", "--pack", "--images", "--work"):
        parser.add_argument(name, type=lambda text: Path(text).resolve(), required=True)
    for name in ("--player", "--videos", "--mediamtx"):
        parser.add_argument(name, type=lambda text: Path(text).resolve())
    parser.add_argument("--image", required=True)
    parser.add_argument("--graphics", default="gpu", choices=("gpu", "host-cpu", "guest-cpu"))
    parser.add_argument("--profile", default="automation", help="devices of most parts: 2 processors, 2 GiB, 720x1280")
    parser.add_argument("--size-profile", default="testing", help="the device of the part `size`")
    parser.add_argument("--only", type=lambda text: [name for name in text.split(",") if name], default=[])
    parser.add_argument("--any-load", action="store_true")
    parser.add_argument("--short", action="store_true")
    parser.add_argument("--summary", action="store_true")
    parser.add_argument("--passes", type=int, default=3, help="how often what is missing is tried")
    parser.add_argument("--wait-quiet", type=float, default=10, help="minutes a measurement waits for a quiet computer")
    parser.add_argument("--until", help="HH:MM: nothing begins after it")
    parser.add_argument("--boot-limit", type=float, default=1200)
    for name, port in (("--first-port", 7200), ("--adb-port", 5158), ("--media-port", 29889)):
        parser.add_argument(name, type=int, default=port)
    parser.add_argument("--one", help=argparse.SUPPRESS)        # the child process of one measurement
    options = parser.parse_args()
    unknown = [name for name in options.only if name not in PARTS]
    if unknown:
        parser.error(f"no part {', '.join(unknown)}; there are {', '.join(PARTS)}")
    if options.adb_port == 5037:
        parser.error("port 5037 is the ADB server of everything else on this computer")
    wanted = options.only or list(PARTS)
    needed = {"video": ("player", "videos"), "video_watched": ("player", "videos"), "stream": ("mediamtx",)}
    for name in (name for part in wanted for name in needed.get(part, ()) if getattr(options, name) is None):
        parser.error(f"--{name} is needed")
    options.waits = SHORT if options.short else Waits()
    options.keys = [f"{name}-{number + 1}" for name in PARTS if name in wanted
                    for number in range(1 if options.short else PARTS[name].rounds)]
    options.round = int(options.one.rsplit("-", 1)[1]) if options.one else 0
    return options


def ends_at(word: str | None, now: datetime) -> datetime | None:
    """The next time the clock shows `word`."""
    if not word:
        return None
    ends = now.replace(**dict(zip(("hour", "minute"), map(int, word.split(":")))), second=0, microsecond=0)
    return ends if ends > now else ends + timedelta(days=1)


def about(options: argparse.Namespace) -> dict:
    """What was measured, and how: results of anything else do not count for this run."""
    def digest(file: Path) -> str:
        return hashlib.sha256(file.read_bytes()).hexdigest()[:16]

    return {"image": options.image, "pack": {"name": options.pack.name, "crosvm": digest(options.pack / "crosvm.exe")},
            "programs": {"name": options.programs.name, **{name: digest(options.programs / f"{name}.exe") for name in ("luzd", "luzvm")}},
            "graphics": options.graphics, "profile": options.profile, "trial": options.any_load or options.short}


def run_one(options: argparse.Namespace) -> int:
    """The child process: one measurement. What it notes is on the disk at once."""
    part, found, ended = PARTS[part_of(options.one)], {}, {"key": options.one}

    def note(name: str, value) -> None:
        found[name] = value
        write_json(options.work / "now.json", ended | {"found": found})
        print(f"{time.strftime('%H:%M:%S')} {options.one} {name} {json.dumps(value, ensure_ascii=False)[:400]}", flush=True)

    block_check.ADB[:] = ["adb", "-P", str(options.adb_port)]
    os.environ.update(part.environment)
    bench = None
    try:
        bench = Bench(options, note) if part.service else SimpleNamespace(options=options, note=note, waits=options.waits)
        part.run(bench)
        ended["ended"] = True
    except Exception as error:      # noted by the parent; the other measurements go on
        ended |= {"error": f"{type(error).__name__}: {error}", "at": traceback.format_exc()[-900:]}
        with contextlib.suppress(OSError):
            block_check.keep_logs(options.work)
    finally:
        if part.service and bench:
            bench.end()
    write_json(options.work / "now.json", ended | {"found": found})
    return int("error" in ended)


def lacking(part: Part, options: argparse.Namespace) -> str | None:
    free = psutil.virtual_memory().available >> 20
    if part.service and free < part.memory_mib + 1536:
        return f"only {free} MiB of memory free"
    disk = shutil.disk_usage(options.work).free >> 30
    return f"only {disk} GiB free on the disk" if part.service and disk < LEAST_DISK_GIB else None


def end_tree(process: subprocess.Popen) -> None:
    with contextlib.suppress(psutil.Error):
        top = psutil.Process(process.pid)
        members = [*top.children(recursive=True), top]
        for member in members:
            with contextlib.suppress(psutil.Error):
                member.kill()
        psutil.wait_procs(members, timeout=30)
    with contextlib.suppress(subprocess.TimeoutExpired):
        process.wait(30)


def measure(options: argparse.Namespace, key: str) -> dict:
    """One measurement in its own process, between two looks at the load."""
    part = PARTS[part_of(key)]
    record = {"part": part_of(key), "round": int(key.rsplit("-", 1)[1]), "started": time.strftime("%Y-%m-%d %H:%M:%S")}
    before = loads_before(1, 3) if options.any_load else wait_quiet(options.wait_quiet)
    lack = lacking(part, options)
    if lack or not (options.any_load or quiet(before)):
        return record | {"state": SKIPPED, "load": {"before": before}, "why": lack or f"a load of {START_BELOW:.0f} % or more"}
    (options.work / "now.json").unlink(missing_ok=True)
    began, us = time.monotonic(), psutil.Process()
    watch = LoadWatch(Family(lambda: [us, *us.children(recursive=True)]).seconds)
    child = subprocess.Popen([sys.executable, __file__, *sys.argv[1:], "--one", key], creationflags=block_check.HIDDEN)
    error = None
    try:
        code = child.wait(part.minutes * 60 * (3 if options.any_load else 1))
        error = f"ended with exit code {code}" if code else None
    except subprocess.TimeoutExpired:
        error = "took longer than its limit"
    finally:
        end_tree(child)
        load = {"before": before, **watch.end()}
    end_ours(options.work)
    now = read_json(options.work / "now.json") or {}
    error = now.get("error") or error or (None if now.get("ended") else "left no result")
    spoiled = part.timed and not options.any_load and load.get("disturbed_s", 0) > 0
    return record | {"state": FAILED if error else DISTURBED if spoiled else DONE, "seconds": round(time.monotonic() - began),
                     "load": load, "found": now.get("found") or {}, **({"error": error, "at": now.get("at")} if error else {})}


def set_up(options: argparse.Namespace) -> subprocess.Popen:
    """The environment of every process of this run, and its ADB server."""
    for name in ("config", "data", "tmp", "results"):
        (options.work / name).mkdir(parents=True, exist_ok=True)
    end_ours(options.work)
    os.environ.pop("LUZ_LOW_MEMORY_MIB", None)
    os.environ.update(LUZD_ENDPOINT=rf"\\.\pipe\luzarix-emulator-numbers-{os.getpid()}", LUZD_DATA_DIR=str(options.work / "data"),
                      LUZD_CONFIG_DIR=str(options.work / "config"), TEMP=str(options.work / "tmp"), TMP=str(options.work / "tmp"),
                      ANDROID_ADB_SERVER_PORT=str(options.adb_port), PYTHONIOENCODING="utf-8")
    write_json(options.work / "config" / "settings.json", {
        "runtime_exe": str(options.programs / "luzvm.exe"), "crosvm": str(options.pack / "crosvm.exe"),
        "images_dir": str(options.images), "download": {"source": "http://127.0.0.1:9/releases"}})      # nobody's address
    # the server of a run that was cut off would stay after this one
    subprocess.run(["adb", "-P", str(options.adb_port), "kill-server"], capture_output=True, timeout=60, creationflags=block_check.HIDDEN)
    return subprocess.Popen(["adb", "-P", str(options.adb_port), "nodaemon", "server"], stdin=subprocess.DEVNULL,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=block_check.HIDDEN)


def show(records: Records) -> None:
    summary = records.summary()
    for part, paths in HEADLINES.items():
        for path in paths:
            seen = summary.get(part, {}).get(path)
            if seen:
                print(f"{part:20} {path:36} {seen['median']:>10} ({seen['lowest']} to {seen['highest']}, {seen['runs']} runs)")
    android = over_boots(records.android_boots())
    print(f"Android: {android['boots']} boots, {android['with_trouble']} with trouble")
    for name, seen in android["seen"].items():
        print(f"  {name}: in {seen['boots']} boots, {seen['times']} times")
    for key, record in records.all().items():
        verdict = (record.get("found") or {}).get("check") or {}
        if "passed" in verdict:
            print(f"{key} {'passed' if verdict['passed'] else 'DID NOT PASS'} {json.dumps(verdict.get('failed_by'))[:400]}")
        before = [f"{seen['state']} {seen.get('error') or seen.get('why') or ''}".strip()[:150] for seen in records.attempts(key)]
        if before:
            print(f"{key} {record['state']} after {len(before)} more: {'; '.join(before)}")


def disk_of(folder: Path) -> str:
    """Maker and bus of the disk the devices lie on: the targets are for NVMe, starts on a slow disk say nothing about them."""
    line = f"$d = Get-Partition -DriveLetter {folder.drive[:1]} | Get-Disk; \"$($d.FriendlyName), $($d.BusType)\""
    try:
        done = subprocess.run(["powershell", "-NoProfile", "-Command", line], capture_output=True, text=True, timeout=120,
                              creationflags=block_check.HIDDEN)
    except (OSError, subprocess.TimeoutExpired):
        return "not known"
    return done.stdout.strip() or "not known"


def save_all(options: argparse.Namespace, records: Records) -> None:
    computer = {"disk": options.disk, "processor": platform.processor(), "processors": psutil.cpu_count(), "windows": platform.version(),
                "memory_mib": psutil.virtual_memory().total >> 20}
    write_json(options.work / "numbers.json", {"about": records.about, "computer": computer, "summary": records.summary(),
                                               "android": over_boots(records.android_boots()),
                                               "earlier": {key: seen for key in records.all() if (seen := records.attempts(key))},
                                               "results": records.all()})


def run_all(options: argparse.Namespace, records: Records) -> None:
    ends = ends_at(options.until, datetime.now())
    for number in range(options.passes):
        for key in records.missing(options.keys):
            if ends and datetime.now() >= ends:
                print(f"{options.until} is over, nothing more begins")
                return
            print(f"{time.strftime('%H:%M:%S')} {key}, pass {number + 1}", flush=True)
            record = measure(options, key)
            records.put(key, record)
            save_all(options, records)
            print(f"{time.strftime('%H:%M:%S')} {key} {record['state']} {record.get('why') or record.get('error') or ''} "
                  f"{json.dumps(record['load'])}", flush=True)


def main() -> int:
    options = read_options()
    if options.one:
        return run_one(options)
    records = Records(options.work / "results", about(options))
    if not options.summary:
        options.disk = disk_of(options.work)
        print(f"devices lie on {options.disk}", flush=True)
        adb = set_up(options)
        ctypes.windll.kernel32.SetThreadExecutionState(STAY_AWAKE)
        try:
            run_all(options, records)
        finally:
            ctypes.windll.kernel32.SetThreadExecutionState(LET_SLEEP)
            end_tree(adb)
            end_ours(options.work)
        if not options.only and not records.missing(options.keys):
            shutil.rmtree(options.work / "data", ignore_errors=True)        # the prepared disk was for a run that goes on
    show(records)
    missing = {key: records.state(key) or "not begun" for key in records.missing(options.keys)}
    print("missing:", json.dumps(missing) if missing else "nothing")
    return int(bool(missing))


if __name__ == "__main__":
    sys.exit(main())
