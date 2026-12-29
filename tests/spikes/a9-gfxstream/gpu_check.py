# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""GPU spike check (WU-A9-01): one device per graphics mode, the same scenario, one report.

    python tests/spikes/a9-gfxstream/gpu_check.py --mode gpu --crosvm <crosvm.exe with gfxstream> [--keep]

Modes (`device.json` `graphics`): `guest-cpu` (today: SwiftShader in the guest, 2D scanout), `gpu` (gfxstream on the
host's Vulkan driver), `host-cpu` (gfxstream on SwiftShader next to crosvm). Measures: boot, renderer
(`dumpsys SurfaceFlinger`), idle CPU of the guest and of the host processes, a scroll scenario (Settings and the
launcher) with frame times p50 / p90 / p95 / p99 and jank from `dumpsys gfxinfo`, host GPU 3D load of the device's
processes and the adapter's dedicated video memory above the baseline taken before the device started (the
per-process counter overcounts gfxstream's imports, `vram_check.py`), frames published to the ring, ANR and crashes;
per window also gfxstream's guest -> host traffic (synchronous calls per frame, `gfxstream_stats.py`) and the ANRs
that happened in it. The newest ring frame is saved as PNG next to the report.
"""

from __future__ import annotations

import argparse
import csv
import importlib.util
import io
import json
import re
import subprocess
import sys
import threading
import time
from datetime import date
from pathlib import Path

import psutil

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from spike_device import SpikeDevice  # noqa: E402
import gfxstream_stats  # noqa: E402

_spec = importlib.util.spec_from_file_location("frame_ring_check", HERE.parent / "a4-frames" / "frame_ring_check.py")
frames = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(frames)

REPORTS = dev_path("reports")
SETTLE_S, IDLE_S = 60, 30
OPCODES = gfxstream_stats.opcode_names()              # names in the traffic report with $GFXSTREAM_SOURCE set
W, H = 720, 1280


def guest_cpu(device: SpikeDevice) -> tuple[int, int]:
    """(busy, total) jiffies of all guest CPUs."""
    # The line itself: ADB may print its own messages (a restarted server) first, or nothing on a busy host.
    for attempt in range(6):
        line = next((line for line in device.shell("head -1 /proc/stat").splitlines() if line.startswith("cpu ")), None)
        if line:
            break
        time.sleep(2)
    else:
        raise RuntimeError("ADB returned no /proc/stat line in 6 attempts")
    fields = [int(v) for v in line.split()[1:]]
    idle = fields[3] + fields[4]
    return sum(fields) - idle, sum(fields)


def host_processes(device: SpikeDevice) -> list[psutil.Process]:
    root = psutil.Process(device.process.pid)
    return [p for p in root.children(recursive=True) if p.name().lower() == "crosvm.exe"]


def host_cpu_seconds(processes: list[psutil.Process]) -> float:
    total = 0.0
    for process in processes:
        try:
            times = process.cpu_times()
            total += times.user + times.system
        except psutil.Error:
            pass
    return total


class GpuCounters:
    """Samples `GPU Engine` 3D utilisation of the device's processes and the adapter's dedicated memory (typeperf)."""

    baseline_mb = 0.0                       # the adapter's dedicated usage before the device started (main)

    def __init__(self, seconds: int):
        self.seconds = seconds              # typeperf samples slower than 1 s (wildcard counters): ~1.4x the window
        self.process = subprocess.Popen(
            ["typeperf", r"\GPU Engine(*engtype_3D)\Utilization Percentage", r"\GPU Adapter Memory(*)\Dedicated Usage",
             "-si", "1", "-sc", str(seconds)], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)

    def result(self, pids: set[int]) -> dict:
        out, _ = self.process.communicate(timeout=120 + self.seconds)
        rows = [row for row in csv.reader(io.StringIO(out)) if len(row) > 2]
        if len(rows) < 2:
            return {}
        header, samples = rows[0], rows[1:]
        utilisation, memory = [], []
        for sample in samples:
            load, dedicated = 0.0, 0.0
            for name, value in zip(header[1:], sample[1:]):
                try:
                    number = float(value)
                except ValueError:
                    continue
                if "Adapter Memory" in name:
                    dedicated = max(dedicated, number)
                    continue
                match = re.search(r"pid_(\d+)_", name)
                if match and int(match.group(1)) in pids:
                    load += number
            utilisation.append(load)
            memory.append(dedicated)
        return {"gpu_3d_percent_avg": round(sum(utilisation) / len(utilisation), 1),
                "gpu_3d_percent_max": round(max(utilisation), 1),
                "vram_device_mb_max": round(max(memory) / 2**20 - GpuCounters.baseline_mb, 1)}


def adapter_baseline_mb() -> float:
    """The adapter's dedicated usage now (median of 5 samples), MB."""
    out = subprocess.run(["typeperf", r"\GPU Adapter Memory(*)\Dedicated Usage", "-sc", "5"], capture_output=True,
                         text=True, timeout=60).stdout
    values = []
    for row in [r for r in csv.reader(io.StringIO(out)) if len(r) > 2][1:]:
        numbers = [float(v) for v in row[1:] if re.fullmatch(r"[\d.]+", v)]
        if numbers:
            values.append(max(numbers) / 2**20)
    return sorted(values)[len(values) // 2] if values else 0.0


def gfxinfo(text: str) -> dict:
    keys = {"frames": r"Total frames rendered: (\d+)", "janky": r"Janky frames: (\d+) \(([\d.]+)%\)",
            "p50_ms": r"50th percentile: (\d+)ms", "p90_ms": r"90th percentile: (\d+)ms",
            "p95_ms": r"95th percentile: (\d+)ms", "p99_ms": r"99th percentile: (\d+)ms",
            "gpu_p50_ms": r"50th gpu percentile: (\d+)ms", "gpu_p95_ms": r"95th gpu percentile: (\d+)ms"}
    result = {}
    for key, pattern in keys.items():
        match = re.search(pattern, text)
        if match:
            result[key] = int(match.group(1))
            if key == "janky":
                result["janky_percent"] = float(match.group(2))
    return result


def scroll(device: SpikeDevice, package: str, start: str, rounds: int = 12) -> dict:
    device.shell(start)
    time.sleep(3)
    device.shell(f"dumpsys gfxinfo {package} reset >/dev/null")
    loop = (f"for i in $(seq {rounds}); do cmd input swipe {W // 2} {H * 3 // 4} {W // 2} {H // 4} 250; sleep 0.4; "
            f"cmd input swipe {W // 2} {H // 4} {W // 2} {H * 3 // 4} 250; sleep 0.4; done")
    device.shell(loop, timeout=300)
    return gfxinfo(device.shell(f"dumpsys gfxinfo {package}"))


def start_consumer(exe: str | None, device: SpikeDevice, seconds: int, out: Path):
    """The consumer example of `luz-frames` (texture consumer when the VM shares textures), or None."""
    if not exe:
        return None
    ring = rf"Local\luzarix-frames-{device.uuid}-0"
    return subprocess.Popen([exe, ring, str(seconds), str(out)], stdout=subprocess.PIPE, text=True)


def consumer_result(process, out: Path, png: Path) -> dict:
    if process is None:
        return {}
    stdout, _ = process.communicate(timeout=120)
    try:
        result = json.loads(stdout.strip().splitlines()[-1])
    except (ValueError, IndexError):
        return {"error": stdout[-300:]}
    if result.get("stride") and out.exists():
        data = out.read_bytes()
        frames.write_png(png, result["width"], result["height"], result["stride"], frames.opaque(data))
        out.unlink()
        result["png"] = str(png)
    return result


def anr_count(device: SpikeDevice) -> int:
    return device.shell("logcat -b events -d").count("am_anr")


def measure_window(device: SpikeDevice, seconds: int, action=None, consumer: str | None = None,
                   tag: str = "") -> dict:
    # A framework restart under load can leave the screen off (power mode 0): no frames at all (2026-12-18).
    device.shell("input keyevent KEYCODE_WAKEUP")
    processes = host_processes(device)
    pids = {p.pid for p in processes} | {device.process.pid}
    stats = gfxstream_stats.find(p.pid for p in processes)          # gpu / host-cpu modes with gfxstream patch 0003
    anr_before = anr_count(device)
    traffic_before = stats.start_window() if stats else None
    raw = REPORTS / f"a9-{tag}.rgba"
    reader = start_consumer(consumer, device, seconds - 3, raw)
    counters = GpuCounters(seconds)
    psutil.cpu_percent(None)                # the host's total load over this window starts here
    guest_before, host_before, start = guest_cpu(device), host_cpu_seconds(processes), time.monotonic()
    result = action() if action else None
    remaining = seconds - (time.monotonic() - start)
    if remaining > 0:
        time.sleep(remaining)
    elapsed = time.monotonic() - start
    traffic = gfxstream_stats.window(traffic_before, stats.read(), elapsed, OPCODES) if stats else None
    guest_after, host_after = guest_cpu(device), host_cpu_seconds(processes)
    busy, total = guest_after[0] - guest_before[0], guest_after[1] - guest_before[1]
    cpus = int(device.spec["cpus"])
    window = {"seconds": round(elapsed, 1),
              "guest_cpu_cores": round(busy / total * cpus, 2) if total else None,
              "host_cpu_cores": round((host_after - host_before) / elapsed, 2),
              "host_total_cpu_percent": psutil.cpu_percent(None), **counters.result(pids),
              "anr": anr_count(device) - anr_before}
    if traffic is not None:
        window["traffic"] = traffic
    if result is not None:
        window["frames"] = result
    if reader is not None:
        window["consumer"] = consumer_result(reader, raw, REPORTS / f"a9-{tag}.png")
    return window


def host_load() -> dict:
    """What else runs on the host: free memory, a running build, the busiest other processes (an A/B needs equal load)."""
    builds = {"clang-cl.exe", "ninja.exe", "cl.exe", "link.exe", "lld-link.exe", "rustc.exe"}
    names = {p.info["name"] for p in psutil.process_iter(["name"]) if p.info["name"]}
    for process in psutil.process_iter():
        try:
            process.cpu_percent(None)
        except psutil.Error:
            pass
    time.sleep(3)
    busy = []
    for process in psutil.process_iter(["name"]):
        try:
            busy.append((process.cpu_percent(None) / psutil.cpu_count(), process.info["name"]))
        except psutil.Error:
            pass
    return {"free_ram_gb": round(psutil.virtual_memory().available / 2**30, 1),
            "build_running": sorted(names & builds),
            "busiest_cores": [{"name": name, "cores": round(share / 100 * psutil.cpu_count(), 2)}
                              for share, name in sorted(busy, reverse=True)[:5]]}


def ring_frame(device: SpikeDevice, path: Path) -> dict:
    ring = frames.Ring(rf"Local\luzarix-frames-{device.uuid}-0")
    newest = ring.newest()
    if newest is None:
        return {"published": ring.published, "saved": False}
    entry, pixels = newest
    if entry["stride"] == 0:
        return {"published": ring.published, "saved": False, "texture_frame": True}
    frames.write_png(path, entry["width"], entry["height"], entry["stride"], frames.opaque(pixels))
    sample = pixels[::4096]
    return {"published": ring.published, "saved": True, "width": entry["width"], "height": entry["height"],
            "distinct_bytes": len(set(sample))}


# The gfxstream Vulkan driver the loader takes: the vendor APEX's, or the board's own in /vendor when the image's rule
# leaves `ro.vulkan.apex` empty in the GPU mode (ADR 0020, `rom/packages/luzarix-gfxstream-vk`).
APEX_VULKAN = "/apex/com.google.cf.vulkan/lib64/hw/vulkan.ranchu.so"
VENDOR_VULKAN = "/vendor/lib64/hw/vulkan.ranchu.so"


def loaded_vulkan(device: SpikeDevice) -> str:
    return APEX_VULKAN if device.shell("getprop ro.vulkan.apex").strip() else VENDOR_VULKAN


def use_guest_vulkan(device: SpikeDevice, driver: Path, props: list[str] = ()) -> dict:
    """Runs Android on another guest Vulkan driver until the device stops: bind-mounts `driver` over the image's,
    sets `props` (`name=value`, e.g. a driver switch for an A/B on one build), then restarts the framework so every
    process loads it (`rom/packages/luzarix-gfxstream-vk`)."""
    staged, target = "/data/local/tmp/luz-vulkan.so", loaded_vulkan(device)
    device.adb("push", str(driver), staged)
    setprops = "".join(f"setprop {name} {value}; " for name, value in (p.split("=", 1) for p in props))
    device.shell(f"su 0 sh -c 'L=$(ls -Z {target} | cut -d\" \" -f1); chmod 644 {staged}; chcon $L {staged}; "
                 f"mount --bind {staged} {target}; {setprops}setprop sys.boot_completed 0; stop; start'")
    started = time.time()
    while device.shell("getprop sys.boot_completed").strip() != "1":
        if time.time() - started > 240:
            raise TimeoutError("the framework did not come back on the guest Vulkan driver")
        time.sleep(3)
    return {"driver": driver.name, "over": target, "restart_s": round(time.time() - started, 1)}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=("guest-cpu", "gpu", "host-cpu"), required=True)
    parser.add_argument("--crosvm")
    parser.add_argument("--image")
    parser.add_argument("--cpus", type=int, default=2)
    parser.add_argument("--memory", type=int, default=2048)
    parser.add_argument("--keep", action="store_true")
    parser.add_argument("--consumer", help="texture_check example of luz-frames: a consumer during the scrolls")
    parser.add_argument("--idle-seconds", type=int, default=IDLE_S, help="length of the idle window (300 = a 5-min idle)")
    parser.add_argument("--guest-vulkan", type=Path, help="another guest Vulkan driver (.so) for this run (bind mount)")
    parser.add_argument("--setprop", action="append", default=[], metavar="NAME=VALUE",
                        help="system property set before the framework restart of --guest-vulkan (repeatable)")
    parser.add_argument("--tag", default="", help="suffix of the report name")
    args = parser.parse_args()
    if args.setprop and not args.guest_vulkan:
        parser.error("--setprop needs --guest-vulkan (it is applied with its framework restart)")

    REPORTS.mkdir(parents=True, exist_ok=True)
    GpuCounters.baseline_mb = adapter_baseline_mb()
    report: dict = {"vram_baseline_mb": round(GpuCounters.baseline_mb, 1), "mode": args.mode, "date": date.today().isoformat(), "cpus": args.cpus, "memory_mib": args.memory, "host_load": host_load()}
    device = SpikeDevice(args.image, adb_port=6561, name=f"a9-{args.mode}", keep_disks=args.keep,
                         crosvm=args.crosvm, graphics=args.mode, cpus=args.cpus, memory_mib=args.memory)
    try:
        device.start(boot_timeout=420)
        report["boot_s"] = device.boot_seconds
        if args.guest_vulkan:
            report["guest_vulkan"] = use_guest_vulkan(device, args.guest_vulkan, args.setprop)
            report["guest_vulkan"]["props"] = args.setprop
        device.shell("svc power stayon true; settings put system screen_off_timeout 1800000; "
                     "locksettings set-disabled true; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        report["props"] = {name: device.shell(f"getprop {name}") for name in
                           ("ro.hardware.egl", "ro.hardware.vulkan", "ro.vulkan.apex", "ro.boot.hardware.gltransport",
                            "ro.boot.cpuvulkan.version", "ro.boot.hardware.angle_feature_overrides_disabled")}
        maps = device.shell("su 0 sh -c 'cat /proc/$(pidof surfaceflinger)/maps'")
        report["vulkan_driver"] = sorted({line.split()[-1] for line in maps.splitlines() if "/hw/vulkan." in line})
        sf = device.shell("dumpsys SurfaceFlinger")
        report["renderer"] = [line.strip() for line in sf.splitlines() if re.search(r"GLES:|RenderEngine|EGL ", line)][:6]
        time.sleep(SETTLE_S)
        device.shell("input keyevent HOME")
        time.sleep(3)
        report["idle"] = measure_window(device, args.idle_seconds)
        tag = f"{args.mode}-{report['date']}"
        report["settings"] = measure_window(
            device, 45, lambda: scroll(device, "com.android.settings", "am start -W -a android.settings.SETTINGS"),
            args.consumer, f"{tag}-settings")
        report["launcher"] = measure_window(
            device, 45, lambda: scroll(device, "com.android.launcher3", "input keyevent HOME"),
            args.consumer, f"{tag}-launcher")
        report["ring"] = ring_frame(device, REPORTS / f"a9-{args.mode}-{report['date']}.png")
        events = device.shell("logcat -b events -d")
        report["anr"] = events.count("am_anr")
        report["crash"] = events.count("am_crash")
        report["tombstones"] = len(list(device.dir.glob("tombstones/*")))
        log = device.dir / "crosvm.log"
        report["crosvm_errors"] = [line for line in log.read_text(encoding="utf-8", errors="replace").splitlines()
                                   if " ERROR " in line][:15] if log.exists() else []
    except BaseException as error:
        report["error"] = repr(error)
        raise
    finally:
        report["device_dir"] = str(device.dir)
        out = REPORTS / f"a9-{args.mode}-{report['date']}{'-' + args.tag if args.tag else ''}.json"
        out.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        print(json.dumps(report, indent=2, ensure_ascii=False))
        device.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
