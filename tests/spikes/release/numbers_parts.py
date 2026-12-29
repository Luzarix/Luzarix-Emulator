# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Measurements of `release_numbers.py` that need no moving picture: starts, rest, sleep, size, and the computer without us."""

from __future__ import annotations

import re
import statistics
import subprocess
import sys
import time

import psutil
from PIL import Image

from block_check import HIDDEN, REPO, ApiError
from numbers_costs import MIB, HostMeter, adapter_mib, crashes, guest_busy, memory_of, on_disk_mib
from numbers_load import Processor
from numbers_records import figures, read_json
from numbers_troubles import LogPlace, troubles

SETTINGS = "am start -W -a android.settings.SETTINGS"
KEPT = "/data/local/tmp"
GIVEN = "MiB given back"
SAME = "cat /proc/sys/kernel/random/boot_id; pidof system_server"
APPS = ("org.fossify.gallery", "org.fossify.contacts", "org.fossify.filemanager")
SHOWN = ("logcat -d -v monotonic -b events 2>/dev/null | "
         "grep -E 'wm_activity_launch_time.*[Ll]auncher|wm_boot_animation_done|sf_stop_bootanim|boot_progress_enable_screen'")
DARK = 4            # mean brightness of 255: a black screen has 0.4, "Phone is starting" over a dark wallpaper 12


def boot(bench) -> None:
    """The first and the second boot of a plain device, and the first one from the image's prepared disk."""
    info = bench.create(prepared=False)
    first = bench.boot(info)
    time.sleep(bench.waits.settled)         # Android ends the work of a first boot
    bench.note("first", first | {"stop_s": bench.stop(info)})
    bench.note("second", bench.boot(info) | {"stop_s": bench.stop(info)})
    bench.delete(info)
    bench.prepare()
    began = time.time()
    info = bench.create(prepared=True)
    created = round(time.time() - began, 1)
    if not info.get("prepared"):
        raise RuntimeError("the device did not start from the prepared disk")
    bench.note("from_prepared", bench.boot(info) | {"create_s": created, "stop_s": bench.stop(info)})


def rest(bench, info: dict, seconds: float) -> None:
    """Waits until the device has been up for `seconds`."""
    time.sleep(max(0.0, bench.booted[info["id"]] + seconds - time.time()))


def idle(bench) -> None:
    """A device nobody looks at or talks to: the guest notes its own processor times, ADB is disconnected meanwhile."""
    device, info = bench.running(power_mode="balanced")
    lead = int(max(15, bench.booted[info["id"]] + bench.waits.idle_from - time.time()))
    seconds = int(bench.waits.idle_for)
    device.shell(f"nohup sh -c 'sleep {lead}; cat /proc/stat > {KEPT}/before; sleep {seconds}; cat /proc/stat > {KEPT}/after' "
                 ">/dev/null 2>&1 &")
    bench.detach(device)
    time.sleep(lead)
    members = bench.processes(info)
    bench.note("memory_at_first", memory_of(members))
    meter = HostMeter(bench, info)
    time.sleep(seconds)
    used = meter.read()
    bench.note("host", used | {"percent_of_one_core": round(100 * used["device"], 2)})
    bench.note("memory_at_last", memory_of(members) | {"service_says": device.call("vm.stats")["memory"]})
    bench.note("power", device.call("vm.status").get("power"))
    time.sleep(2)
    device.connect_adb()
    processors = int(device.shell("nproc"))
    busy = guest_busy(device.shell(f"cat {KEPT}/before"), device.shell(f"cat {KEPT}/after"), processors)
    bench.note("guest", {"processors": processors, "busy": busy} | crashes(device))
    bench.note("method", guest_in_the_host_time(bench, device, info, processors))


def idle_when_short(bench) -> None:
    """The same rest on a computer that runs short of memory: the device gives Android's file cache back (ADR 0039). How short
    it is says the environment of the part."""
    device, info = bench.running(power_mode="balanced")
    names = running_apps(device)
    bench.detach(device)
    members = bench.processes(info)
    bench.note("before", memory_of(members))
    rest(bench, info, bench.waits.short_for)
    bench.note("after", memory_of(members))
    said = [line for line in device.log().splitlines() if GIVEN in line]
    bench.note("said", said[-3:])
    device.connect_adb()
    bench.note("events", crashes(device) | {"apps_ended": sorted(names - running_apps(device))})
    if not said:
        raise RuntimeError("the device was not asked for its file cache")


def running_apps(device) -> set[str]:
    return {line.split()[-1] for line in device.shell("ps -A -o NAME").splitlines() if "." in line}


def guest_in_the_host_time(bench, device, info: dict, processors: int) -> dict:
    """The guest keeps all its processors busy: on a quiet computer its processes on the host use as many, on a full one what
    others leave them. Shows that the numbers of the host hold the guest's."""
    device.shell(f"for i in $(seq {processors}); do (timeout 40 sh -c 'while :; do :; done' >/dev/null 2>&1 &); done")
    time.sleep(2)
    meter, computer = HostMeter(bench, info), Processor()
    time.sleep(10)
    host = meter.read()["device"]
    return {"guest_full": processors, "host": host,
            "others": round(computer.percent() / 100 * (psutil.cpu_count() or 1) - host, 2)}


def suspend(bench) -> None:
    """Android is saved and goes on: only `guest-cpu` devices can (ADR 0040)."""
    device, info = bench.running(mode="guest-cpu")
    device.shell(SETTINGS)
    rest(bench, info, bench.waits.settled)
    before = device.shell(SAME)
    bench.detach(device)
    members, began = bench.processes(info), time.time()
    bench.call("devices.suspend", 1200, device=info["id"])
    psutil.wait_procs(members, timeout=60)
    bench.note("suspend_s", round(time.time() - began, 1))
    bench.note("disk", on_disk_mib(bench.folder(info)))
    bench.look_at_disk()
    again = bench.boot(info)
    restored = again["restored"] or {}
    device = bench.attach(info)
    bench.note("go_on", {"ready_ms": restored.get("ready_ms"), "wall_s": again["wall_s"]})
    if not restored.get("resumed") or device.shell(SAME) != before:
        raise RuntimeError(f"Android did not go on where it was: {restored}")


def look(bench, info: dict) -> list[list[float]]:
    """The mean brightness (0 to 255) of the picture, again and again, with the seconds since Android said that it is up."""
    began, seen, refused = time.time(), [], ""
    while time.time() - began < bench.waits.after_boot:
        at = round(time.time() - began, 1)
        try:
            bench.picture(info, bench.work / "start.png")
            with Image.open(bench.work / "start.png") as picture:
                seen.append([at, round(statistics.mean(picture.convert("L").resize((48, 80)).tobytes()), 1)])
        except (RuntimeError, OSError) as error:
            refused = str(error)
            time.sleep(0.2)
    if not seen:
        raise RuntimeError(f"the picture could not be read once: {refused}")
    return seen


def launcher_ms(kernel_ms: int, lines: list[str]) -> int | None:
    """When the launcher had drawn itself, from the start of the virtual machine; `None` while the log does not say it. The log's
    times are moved by what the clock was set by since then: the screen's line also holds the time since the kernel's start."""
    text = "\n".join(lines)
    screen = re.search(r"^\s*([\d.]+)\s.*boot_progress_enable_screen: (\d+)", text, re.MULTILINE)
    shown = re.search(r"^\s*([\d.]+)\s.*wm_activity_launch_time.*[Ll]auncher", text, re.MULTILINE)
    if not screen or not shown:
        return None
    return round(kernel_ms + int(screen[2]) + 1000 * (float(shown[1]) - float(screen[1])))


def first_picture(bench, info: dict) -> dict:
    """One start: when Android says it is up, when the launcher drew itself, and whether the picture was black in between."""
    started = bench.boot(info)
    seen, device, shown, ends = look(bench, info), bench.attach(info), None, time.time() + 120
    while shown is None:
        lines = device.shell(SHOWN).splitlines()
        shown = launcher_ms(started["stages_ms"]["kernel"], lines)
        if shown is None and time.time() > ends:
            raise RuntimeError(f"Android's log does not say when the launcher was shown: {lines[:5]}")
        time.sleep(1)
    return started | {"launcher_ms": shown, "android_says": lines, "pictures": seen, "dark_s": dark_seconds(seen)}


def dark_seconds(seen: list[list[float]]) -> float:
    """How long the screen was black after Android said that it is up: each picture stands for the time until the next one."""
    return round(sum(later[0] - at for (at, level), later in zip(seen, seen[1:]) if level < DARK), 1)


def animation(bench) -> None:
    """The same device with and without the boot animation, in turns; no boot of these is a first one."""
    info = bench.create(prepared=False)
    bench.boot(info)
    time.sleep(bench.waits.settled)
    bench.stop(info)
    seen: dict[str, list[dict]] = {"with": [], "without": []}
    for number in range(1, bench.waits.starts + 1):
        for name, value in (("with", "1"), ("without", "0")):
            config = bench.call("devices.get", device=info["id"])["config"]
            config["boot_properties"] = {"androidboot.enable_bootanimation": value}
            bench.call("devices.update", device=info["id"], config=config)
            seen[name].append(first_picture(bench, info))
            bench.note(f"start_{number}_{name}", {"details": [seen[name][-1]]})
            bench.stop(info)
    for name, starts in seen.items():
        bench.note(name, {key: figures([start[key] for start in starts]) for key in ("boot_ms", "launcher_ms", "dark_s")})


def fill(device, most: int) -> int:
    """Android writes into `most` MiB of its memory, or into what it has left without 400 of them."""
    left = int(re.search(r"MemAvailable:\s+(\d+)", device.shell("cat /proc/meminfo"))[1]) // 1024 - 400
    size = max(100, min(most, left))
    device.shell(f"su 0 sh -c 'mkdir -p {KEPT}/fill && mount -t tmpfs -o size={size + 50}m tmpfs {KEPT}/fill && "
                 f"dd if=/dev/zero of={KEPT}/fill/a bs=1M count={size}'", 300)
    return size


def size(bench) -> None:
    """What a new device of the size most people take grows into: disk, memory, video memory."""
    empty = adapter_mib()
    bench.note("video_memory_before_mib", empty)
    device, info = bench.running(prepared=False, profile=bench.options.size_profile)
    folder, members = bench.folder(info), bench.processes(info)
    bench.note("after_boot", {"disk_mib": on_disk_mib(folder), "memory": memory_of(members)})
    steps = {"home": "input keyevent HOME", "settings": SETTINGS,
             **{app: f"monkey -p {app} -c android.intent.category.LAUNCHER 1" for app in APPS}, "home_again": "input keyevent HOME"}
    video = {}
    for name, action in steps.items():
        device.shell(action)
        time.sleep(6)
        video[name.replace(".", "_")] = round(adapter_mib() - empty, 1)
    bench.note("video_memory_mib", video | {"most": max(video.values())})
    bench.detach(device)
    rest(bench, info, bench.waits.aged)
    bench.note("later", {"up_s": round(time.time() - bench.booted[info["id"]]), "disk_mib": on_disk_mib(folder),
                         "memory": memory_of(members)})
    device.connect_adb()
    filled = fill(device, bench.waits.fill_mib)
    time.sleep(3)
    memory = memory_of(members)
    guest = device.call("vm.stats")["memory"]["guest_mib"]
    bench.note("full", {"filled_mib": filled, "guest_mib": guest, "memory": memory,
                        "beyond_the_guest_mib": memory["working_set_mib"] - guest})
    bench.note("events", crashes(device))
    bench.delete(info)
    time.sleep(5)
    after = adapter_mib()       # what other programs took or gave back meanwhile is in the numbers above
    bench.note("video_memory_after_mib", {"all": after, "changed_by_others": round(after - empty, 1)})


def reserve(bench) -> None:
    """The computer while nothing of ours runs."""
    processor, loads, free = Processor(), [], []
    ends = time.time() + bench.waits.reserve
    while time.time() < ends:
        time.sleep(2)
        loads.append(processor.percent())
        free.append(psutil.virtual_memory().available // MIB)
    processors, total = psutil.cpu_count() or 1, psutil.virtual_memory().total // MIB
    loads.sort()
    bench.note("processors", {"all": processors, "taken_median": round(statistics.median(loads) * processors / 100, 2),
                              "taken_95_percent": round(loads[int(0.95 * len(loads))] * processors / 100, 2)})
    bench.note("memory_mib", {"all": total, "taken_median": total - int(statistics.median(free)), "taken_most": total - min(free)})
    bench.note("video_memory_mib", adapter_mib())


def stability(bench) -> None:
    """`tests/stability/stability_check.py` on the service of this run, silent."""
    report, minutes = bench.work / "stability.json", str(bench.waits.stability_min)
    report.unlink(missing_ok=True)
    command = [sys.executable, str(REPO / "tests" / "stability" / "stability_check.py"), "--image", bench.options.image,
               "--idle-min", minutes, "--scenario-min", minutes, "--adb-server-port", str(bench.options.adb_port),
               "--report", str(report)]
    with open(bench.work / "stability.log", "w", encoding="utf-8") as log, bench.own_ports():
        check = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT, creationflags=HIDDEN)
        muted, log_text = False, ""
        while check.poll() is None:
            time.sleep(20 if muted else 1)
            bench.look_at_disk()
            for info in bench.call("devices.list")["devices"]:
                log_text = LogPlace.whole(bench.folder(info)) or log_text      # the check deletes its device at the end
                if muted:
                    continue
                try:
                    bench.device(info).call("audio.output.set", {"volume": 0, "muted": True})
                    muted = True
                except ApiError:
                    pass                    # its runtime has not started yet
    found = read_json(report) or {}
    bench.note("check", {name: found.get(name) for name in ("passed", "boot_ms", "scenario_rounds", "failed_by", "logcat", "health")})
    bench.android.append({"mode": "auto", "troubles": troubles(log_text, (found.get("health") or {}).get("issues") or [])})
    if "passed" not in found:           # a check that did not pass is a result: repeating it until it does would hide it
        raise RuntimeError(f"the stability check gave no verdict, exit {check.returncode}")
