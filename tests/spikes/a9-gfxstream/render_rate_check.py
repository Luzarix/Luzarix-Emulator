# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Render rate check (WU-A9-04, ADR 0022): what a cap on Android's render rate saves on one GPU device.

    python tests/spikes/a9-gfxstream/render_rate_check.py --crosvm <pack>/crosvm.exe --image <image dir>
        [--rates 0,30,20] [--rounds 2] [--tag <suffix>]
    python tests/spikes/a9-gfxstream/render_rate_check.py --policy --crosvm … --image …

`--policy` checks the runtime's own choice instead (floor `eco`): idle → 20 Hz, a frame-ring consumer → 60 Hz at once
and back to 20 Hz 10 s after it leaves, input → 30 Hz, a pin through `vm.power_mode.set` and its release — each step
by `vm.status` `power` and by the render rate Android reports.

The display keeps its one 60 Hz mode; `Settings.System.peak_refresh_rate` caps the render frame rate (SurfaceFlinger
renders on a divisor of the mode rate, at least 20 Hz: 60 / 30 / 20). For every cap (0 = none) and round, rates
interleaved: the render rate Android reports, then a Settings scroll window and an idle window — frames published to
the ring per second, frames and jank from `gfxinfo`, guest and host CPU, gfxstream's synchronous calls. Report:
`$LUZARIX_REPORTS/a9-render-rate-<date>[-tag].json`.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import re
import tempfile
import time
from datetime import date
from pathlib import Path

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("gpu_check", HERE / "gpu_check.py")
gpu_check = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(gpu_check)

REPORTS = Path(os.environ.get("LUZARIX_REPORTS") or tempfile.gettempdir())


def set_cap(device, hz: int) -> None:
    if hz:
        device.shell(f"settings put system peak_refresh_rate {hz}.0; settings put system min_refresh_rate 0")
    else:
        device.shell("settings delete system peak_refresh_rate; settings delete system min_refresh_rate")


def render_rate(device) -> float | None:
    match = re.search(r"mActiveRenderFrameRate=([\d.]+)", device.shell("dumpsys display"))
    return round(float(match.group(1)), 1) if match else None


def ring_published(device) -> int:
    return gpu_check.frames.Ring(rf"Local\luzarix-frames-{device.uuid}-0").published


def window(device, seconds: int, action=None) -> dict:
    before, start = ring_published(device), time.monotonic()
    result = gpu_check.measure_window(device, seconds, action)
    result["ring_fps"] = round((ring_published(device) - before) / (time.monotonic() - start), 1)
    traffic = result.pop("traffic", None) or {}
    result["sync_calls_per_s"] = traffic.get("replies_per_s")
    result["sync_calls_per_frame"] = traffic.get("replies_per_frame")
    return result


def wait_for(device, mode: str, android_hz: float, seconds: float) -> dict:
    """Polls until `vm.status` reports `mode` and Android renders at `android_hz`; the time it took."""
    started = time.monotonic()
    while True:
        power = device.client.call("vm.status").get("power", {})
        android = render_rate(device)
        if power.get("mode") == mode and android is not None and abs(android - android_hz) < 1:
            return {"mode": mode, "android_hz": android, "after_s": round(time.monotonic() - started, 1),
                    "watched": power.get("watched"), "pinned": power.get("pinned")}
        if time.monotonic() - started > seconds:
            raise AssertionError(f"wanted {mode} at {android_hz} Hz; status {power}, Android {android} Hz")
        time.sleep(0.25)


def policy(device) -> list:
    """The runtime's automatic choice, step by step (ADR 0022)."""
    steps = [("idle", wait_for(device, "eco", 20, 30))]
    ring = gpu_check.frames.Ring(rf"Local\luzarix-frames-{device.uuid}-0")
    ring.register()
    try:
        steps.append(("viewer", wait_for(device, "performance", 60, 5)))
    finally:
        ring.unregister()
    steps.append(("viewer gone", wait_for(device, "eco", 20, 20)))
    device.client.call("input.key", {"key": "KEY_LEFTSHIFT", "action": "press"})
    steps.append(("input", wait_for(device, "balanced", 30, 5)))
    device.client.call("vm.power_mode.set", {"mode": "performance"})
    steps.append(("pinned", wait_for(device, "performance", 60, 5)))
    device.client.call("vm.power_mode.set", {"mode": None})
    steps.append(("released", wait_for(device, "balanced", 30, 15)))
    return steps


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--crosvm", required=True)
    parser.add_argument("--image", required=True)
    parser.add_argument("--rates", default="0,30,20", help="caps in Hz, 0 = no cap")
    parser.add_argument("--rounds", type=int, default=2)
    parser.add_argument("--idle-seconds", type=int, default=30)
    parser.add_argument("--tag", default="")
    parser.add_argument("--policy", action="store_true", help="check the runtime's automatic choice (floor eco)")
    args = parser.parse_args()
    rates = [int(v) for v in args.rates.split(",")]

    REPORTS.mkdir(parents=True, exist_ok=True)
    report: dict = {"date": date.today().isoformat(), "image": Path(args.image).name, "host_load": gpu_check.host_load(),
                    "runs": []}
    device = gpu_check.SpikeDevice(args.image, adb_port=6561, name="a9-render-rate", crosvm=args.crosvm,
                                   graphics="gpu", cpus=2, memory_mib=2048,
                                   power_mode="eco" if args.policy else None)
    try:
        device.start(boot_timeout=420)
        report["boot_s"] = device.boot_seconds
        device.shell("svc power stayon true; settings put system screen_off_timeout 1800000; "
                     "locksettings set-disabled true; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        time.sleep(gpu_check.SETTLE_S)
        if args.policy:
            report["policy"] = policy(device)
            for name, step in report["policy"]:
                print(name, step, flush=True)
            return 0
        for round_ in range(args.rounds):
            for hz in rates:
                set_cap(device, hz)
                time.sleep(3)
                run = {"cap_hz": hz, "round": round_ + 1, "render_hz": render_rate(device)}
                device.shell("input keyevent HOME")
                time.sleep(3)
                run["idle"] = window(device, args.idle_seconds)
                run["settings"] = window(device, 45, lambda: gpu_check.scroll(
                    device, "com.android.settings", "am start -W -a android.settings.SETTINGS"))
                report["runs"].append(run)
                print(json.dumps({k: run[k] for k in ("cap_hz", "round", "render_hz")},),
                      {k: run["settings"].get(k) for k in ("ring_fps", "guest_cpu_cores", "host_cpu_cores",
                                                           "sync_calls_per_s", "host_total_cpu_percent")}, flush=True)
        set_cap(device, 0)
    finally:
        device.stop()
        kind = "render-policy" if args.policy else "render-rate"
        name = f"a9-{kind}-{report['date']}{'-' + args.tag if args.tag else ''}.json"
        (REPORTS / name).write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(REPORTS / name)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
