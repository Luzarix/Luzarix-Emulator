# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Encoder from the texture (WU-A9-03), A/B on one GPU device under the same scroll load:

    python tests/spikes/a9-gfxstream/encode_check.py --crosvm <pack>/crosvm.exe --examples <cargo-target>/release/examples

`pixels`: `encode_ring` (a pixel consumer: crosvm reads each frame back, RGBX → NV12 on the CPU, NVENC from memory);
`textures`: `encode_texture` (a texture consumer: GPU wait, video processor RGBA → NV12, NVENC from the texture).
Per run (30 s, 30 fps, 4 Mbit/s): the example's report, CPU of the encoder process and of crosvm (cores), and the file
checked with ffprobe when it is on PATH. Report: `<dev root>/reports/a9-encode-<date>[-tag].json`.
"""

from __future__ import annotations

import argparse
import json
import shutil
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
sys.path.insert(0, str(HERE))
from spike_device import SpikeDevice  # noqa: E402
import gpu_check  # noqa: E402

REPORTS = dev_path("reports")
SECONDS = 30
SCROLL = ("for i in $(seq 30); do cmd input swipe 360 960 360 320 250; sleep 0.3; "
          "cmd input swipe 360 320 360 960 250; sleep 0.3; done")


def cpu(processes) -> float:
    total = 0.0
    for process in processes:
        try:
            times = process.cpu_times()
            total += times.user + times.system
        except psutil.Error:
            pass
    return total


def probe(path: Path) -> dict:
    if not shutil.which("ffprobe"):
        return {"ffprobe": "not on PATH"}
    out = subprocess.run(["ffprobe", "-v", "error", "-count_frames", "-select_streams", "v:0", "-show_entries",
                          "stream=codec_name,profile,width,height,nb_read_frames", "-of", "json", str(path)],
                         capture_output=True, text=True, timeout=120)
    try:
        return json.loads(out.stdout)["streams"][0]
    except (ValueError, KeyError, IndexError):
        return {"ffprobe_error": out.stderr[-300:]}


def run(device: SpikeDevice, example: Path, name: str) -> dict:
    ring = rf"Local\luzarix-frames-{device.uuid}-0"
    out = REPORTS / f"a9-encode-{name}.h264"
    vm = gpu_check.host_processes(device)
    scroll = threading.Thread(target=lambda: device.shell(SCROLL, timeout=300))
    scroll.start()
    time.sleep(1)
    started = time.monotonic()
    process = subprocess.Popen([str(example), ring, str(SECONDS), str(out), "30", "4000000"],
                               stdout=subprocess.PIPE, text=True)
    handle = psutil.Process(process.pid)
    vm_before, encoder_cpu = cpu(vm), 0.0
    while process.poll() is None:
        try:
            encoder_cpu = cpu([handle])
        except psutil.Error:
            pass
        time.sleep(0.5)
    elapsed = time.monotonic() - started
    report = process.stdout.read().strip()
    scroll.join()
    result = {"path": name, "report": report, "encoder_cpu_cores": round(encoder_cpu / elapsed, 3),
              "crosvm_cpu_cores": round((cpu(vm) - vm_before) / elapsed, 3), "file": probe(out)}
    print(json.dumps(result), flush=True)
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--crosvm", required=True)
    parser.add_argument("--examples", required=True, type=Path)
    parser.add_argument("--tag", default="")
    args = parser.parse_args()
    REPORTS.mkdir(parents=True, exist_ok=True)
    report: dict = {"date": date.today().isoformat(), "runs": []}
    device = SpikeDevice(adb_port=6568, name="a9-encode", crosvm=args.crosvm, graphics="gpu")
    try:
        device.start(boot_timeout=600)
        device.shell("svc power stayon true; settings put system screen_off_timeout 1800000; "
                     "locksettings set-disabled true; input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        time.sleep(60)
        device.shell("am start -W -a android.settings.SETTINGS")
        time.sleep(3)
        for name, example in (("textures", "encode_texture.exe"), ("pixels", "encode_ring.exe"),
                              ("textures-again", "encode_texture.exe")):
            report["runs"].append(run(device, args.examples / example, name))
            time.sleep(3)
    except BaseException as error:
        report["error"] = repr(error)
        raise
    finally:
        out = REPORTS / f"a9-encode-{report['date']}{'-' + args.tag if args.tag else ''}.json"
        out.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        device.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
