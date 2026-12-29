# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Reference scenario (WU-A9-08): the same user steps on a device per graphics mode, one report with jank / p95 / ANR
per step.

    python tests/spikes/a9-gfxstream/scenario_check.py --mode gpu|guest-cpu --crosvm <crosvm.exe> [--steps a,b] [--keep]

Steps: `launcher` (app drawer scrolled), `settings` (a list scrolled), `shade` (notifications and quick settings opened
and closed), `web` (a long page in the browser scrolled), `video` (a 720x1280 30 fps clip played in the browser),
`home` (back to the launcher). The page and the clip are generated here (ffmpeg) and served to the guest over
`adb reverse`; a step whose app is missing from the image is reported as skipped, not failed.

Per step: frame times p50 / p90 / p95 / p99 and jank from `dumpsys gfxinfo` of the step's package, the presented frame
intervals of the browser's layers from `dumpsys SurfaceFlinger --latency` (the last 127 frames), ANR and crash counts of
that step, CPU of the guest and of the host, GPU load, and the host's own load (what else ran — an A/B needs equal
load). Report: `<reports>/a9-scenario-<mode>-<date>.json`, `<reports>` = `$LUZARIX_REPORTS` or the system temp folder.
"""

from __future__ import annotations

import argparse
import functools
import http.server
import importlib.util
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from datetime import date
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from spike_device import ADB, SpikeDevice  # noqa: E402

_spec = importlib.util.spec_from_file_location("gpu_check", HERE / "gpu_check.py")
gpu_check = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(gpu_check)

REPORTS = Path(os.environ.get("LUZARIX_REPORTS") or Path(tempfile.gettempdir()) / "luzarix-reports")
BROWSERS = ("org.chromium.chrome", "com.android.chrome", "org.chromium.webview_shell")
STEPS = ("launcher", "settings", "shade", "web", "video", "home")
SECONDS = {"launcher": 30, "settings": 40, "shade": 40, "web": 40, "video": 30, "home": 15}
W, H = gpu_check.W, gpu_check.H
PAGE = """<!doctype html><meta name=viewport content="width=device-width,initial-scale=1"><title>scroll</title>
<style>body{{margin:0;font:16px sans-serif}}section{{margin:12px;padding:16px;border-radius:16px;
background:linear-gradient(135deg,hsl({h},70%,80%),hsl({h2},70%,60%));box-shadow:0 6px 18px rgba(0,0,0,.35)}}
.glass{{backdrop-filter:blur(8px);background:rgba(255,255,255,.4);padding:8px;border-radius:8px}}</style>
{body}"""
VIDEO = ('<!doctype html><meta name=viewport content="width=device-width,initial-scale=1"><title>video</title>'
         '<body style="margin:0;background:#000"><video src="clip.mp4" autoplay muted loop playsinline '
         'style="width:100%"></video>')


def build_site(folder: Path) -> None:
    sections = "".join(
        f'<section style="--n:{n}"><h2>Section {n}</h2><div class=glass>' + "Lorem ipsum dolor sit amet. " * 40 +
        "</div></section>" for n in range(120))
    (folder / "page.html").write_text(PAGE.format(h=200, h2=320, body=sections), encoding="utf-8")
    (folder / "video.html").write_text(VIDEO, encoding="utf-8")
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "lavfi", "-i", f"testsrc2=size={W}x{H}:rate=30",
                    "-t", "10", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-b:v", "2M", "-an",
                    str(folder / "clip.mp4")], check=True, timeout=120)


def serve(folder: Path) -> tuple[http.server.ThreadingHTTPServer, int]:
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(folder))
    handler.log_message = lambda *args: None
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server, server.server_address[1]


def packages(device: SpikeDevice) -> set[str]:
    return {line.split(":", 1)[1].strip() for line in device.shell("pm list packages").splitlines()
            if line.startswith("package:")}


def home_package(device: SpikeDevice) -> str:
    out = device.shell("cmd package resolve-activity --brief -a android.intent.action.MAIN "
                       "-c android.intent.category.HOME").strip().splitlines()
    return out[-1].split("/")[0] if out and "/" in out[-1] else "com.android.launcher3"


def events_count(device: SpikeDevice) -> tuple[int, int]:
    events = device.shell("logcat -b events -d")
    return events.count("am_anr"), events.count("am_crash")


def swipes(device: SpikeDevice, rounds: int, fx: float = 0.5, top: float = 0.25, bottom: float = 0.75) -> None:
    down = f"{int(W * fx)} {int(H * bottom)} {int(W * fx)} {int(H * top)} 250"
    up = f"{int(W * fx)} {int(H * top)} {int(W * fx)} {int(H * bottom)} 250"
    device.shell(f"for i in $(seq {rounds}); do cmd input swipe {down}; sleep 0.4; cmd input swipe {up}; sleep 0.4; done",
                 timeout=300)


def sf_latency(device: SpikeDevice, package: str) -> dict:
    """Presented-frame intervals of the package's busiest layer (the last 127 frames SurfaceFlinger keeps)."""
    layers = [line.strip() for line in device.shell("dumpsys SurfaceFlinger --list").splitlines() if package in line]
    best: dict = {}
    for layer in layers:
        rows = device.shell(f'dumpsys SurfaceFlinger --latency "{layer}"').splitlines()[1:]
        times = []
        for row in rows:
            parts = row.split()
            if len(parts) == 3 and parts[1].isdigit() and 0 < int(parts[1]) < 2**62:
                times.append(int(parts[1]) / 1e6)
        intervals = [b - a for a, b in zip(times, times[1:]) if b > a]
        if len(intervals) >= 5 and len(intervals) > best.get("intervals", 0):
            ordered = sorted(intervals)
            median = statistics.median(ordered)
            best = {"layer": layer, "intervals": len(intervals), "fps": round(1000 * len(intervals) / sum(intervals), 1),
                    "p50_ms": round(median, 1), "p95_ms": round(ordered[int(len(ordered) * 0.95) - 1], 1),
                    "irregular_percent": round(100 * sum(1 for v in intervals if v > 1.5 * median) / len(intervals), 1)}
    return best


def timed(device: SpikeDevice, package: str, action) -> dict:
    device.shell(f"dumpsys gfxinfo {package} reset >/dev/null")
    action()
    return {"package": package, "gfxinfo": gpu_check.gfxinfo(device.shell(f"dumpsys gfxinfo {package}"))}


def open_url(device: SpikeDevice, browser: str, url: str) -> bool:
    out = device.shell(f"am start -W -a android.intent.action.VIEW -d {url} -p {browser}")
    return "Error" not in out and "Exception" not in out


def run_step(device: SpikeDevice, name: str, context: dict) -> dict:
    browser, home, base = context["browser"], context["home"], context["base_url"]
    if name == "launcher":
        def action():
            device.shell("input keyevent HOME")
            time.sleep(1)
            device.shell(f"input swipe {W // 2} {H * 9 // 10} {W // 2} {H // 5} 300")     # the app drawer
            time.sleep(1)
            swipes(device, 6)
            device.shell("input keyevent HOME")
        return timed(device, home, action)
    if name == "settings":
        return {"package": "com.android.settings", "gfxinfo": gpu_check.scroll(
            device, "com.android.settings", "am start -W -a android.settings.SETTINGS", rounds=8)}
    if name == "shade":
        def action():
            device.shell("input keyevent HOME")
            device.shell("for i in $(seq 8); do cmd statusbar expand-notifications; sleep 0.8; "
                         "cmd statusbar expand-settings; sleep 0.8; cmd statusbar collapse; sleep 0.6; done", timeout=300)
        return timed(device, "com.android.systemui", action)
    if name in ("web", "video"):
        if browser is None:
            return {"skipped": "no browser package in the image"}
        if not open_url(device, browser, f"{base}/{'page' if name == 'web' else 'video'}.html"):
            return {"skipped": f"{browser} did not open {name}.html"}
        time.sleep(5)
        if name == "web":
            result = timed(device, browser, lambda: swipes(device, 10))
        else:
            result = {"package": browser}
            time.sleep(15)
        result["surfaceflinger"] = sf_latency(device, browser)
        return result
    if name == "home":
        def action():
            device.shell("input keyevent HOME")
            time.sleep(3)
            swipes(device, 2, fx=0.5, top=0.3, bottom=0.6)
        return timed(device, home, action)
    raise SystemExit(f"unknown step {name}")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=("guest-cpu", "gpu", "host-cpu"), required=True)
    parser.add_argument("--crosvm")
    parser.add_argument("--image")
    parser.add_argument("--cpus", type=int, default=2)
    parser.add_argument("--memory", type=int, default=2048)
    parser.add_argument("--steps", default=",".join(STEPS))
    parser.add_argument("--keep", action="store_true")
    args = parser.parse_args()
    steps = args.steps.split(",")

    REPORTS.mkdir(parents=True, exist_ok=True)
    gpu_check.GpuCounters.baseline_mb = gpu_check.adapter_baseline_mb()
    report: dict = {"mode": args.mode, "date": date.today().isoformat(), "cpus": args.cpus, "memory_mib": args.memory,
                    "vram_baseline_mb": round(gpu_check.GpuCounters.baseline_mb, 1), "host_load": gpu_check.host_load(),
                    "steps": {}}
    site = tempfile.TemporaryDirectory(prefix="luz-scenario-")
    server = None
    device = SpikeDevice(args.image, adb_port=6563, name=f"a9-scenario-{args.mode}", keep_disks=args.keep,
                         crosvm=args.crosvm, graphics=args.mode, cpus=args.cpus, memory_mib=args.memory)
    try:
        build_site(Path(site.name))
        server, port = serve(Path(site.name))
        device.start(boot_timeout=420)
        report["boot_s"] = device.boot_seconds
        device.shell("svc power stayon true; settings put system screen_off_timeout 1800000; "
                     "locksettings set-disabled true; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        subprocess.run(ADB + ["-s", device.serial, "reverse", f"tcp:{port}", f"tcp:{port}"], capture_output=True,
                       timeout=30)
        installed = packages(device)
        context = {"browser": next((p for p in BROWSERS if p in installed), None), "home": home_package(device),
                   "base_url": f"http://localhost:{port}"}
        report["browser"], report["launcher"] = context["browser"], context["home"]
        report["renderer"] = [line.strip() for line in device.shell("dumpsys SurfaceFlinger").splitlines()
                              if re.search(r"GLES:", line)][:2]
        time.sleep(gpu_check.SETTLE_S)
        for name in steps:
            anr, crash = events_count(device)
            window = gpu_check.measure_window(device, SECONDS[name], lambda n=name: run_step(device, n, context),
                                              tag=f"scenario-{args.mode}-{name}")
            anr_after, crash_after = events_count(device)
            window["anr"], window["crash"] = anr_after - anr, crash_after - crash
            report["steps"][name] = window
        report["tombstones"] = len(list(device.dir.glob("tombstones/*")))
        report["host_load_end"] = gpu_check.host_load()
    except BaseException as error:
        report["error"] = repr(error)
        raise
    finally:
        report["device_dir"] = str(device.dir)
        out = REPORTS / f"a9-scenario-{args.mode}-{report['date']}.json"
        out.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        for name, window in report["steps"].items():
            result = window.get("frames") or {}
            info, sf = result.get("gfxinfo") or {}, result.get("surfaceflinger") or {}
            print(f"{name:9} jank {info.get('janky_percent', '-')}%  p50/p95 {info.get('p50_ms', '-')}/"
                  f"{info.get('p95_ms', '-')} ms  sf fps {sf.get('fps', '-')} irregular {sf.get('irregular_percent', '-')}%  "
                  f"guest {window.get('guest_cpu_cores')} host {window.get('host_cpu_cores')} cores  "
                  f"anr {window.get('anr')} {result.get('skipped', '')}", flush=True)
        print(f"report: {out}", flush=True)
        if server is not None:
            server.shutdown()
        site.cleanup()
        device.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
