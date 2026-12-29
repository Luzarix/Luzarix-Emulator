# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""dEQP subset check (WU-A9-08): small dEQP-VK / dEQP-GLES2 / dEQP-GLES3 subsets on a device per graphics mode.

    python tests/spikes/a9-gfxstream/deqp_check.py --mode gpu --crosvm <crosvm.exe> --deqp <CtsDeqpTestCases folder>

`--deqp` is the `testcases/CtsDeqpTestCases` folder of the Android CTS package (`deqp-binary64`, the data folders
`gles2` `gles3` `gles31` `vulkan` and the case lists); it is not part of this repository. The binary runs from the
guest's shell with a pbuffer surface (no window), so tests that need a swapchain are not in the subsets (the `fbo`
surface type replaces the default framebuffer and fails 18 GLES cases by itself). Failures are recorded (case, status,
description, `known` reason) in `<reports>/a9-deqp-<mode>-<date>.json` (`<reports>` = `$LUZARIX_REPORTS` or the system
temp folder).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from collections import Counter
from datetime import date
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from spike_device import ADB, SpikeDevice  # noqa: E402
from gpu_check import use_guest_vulkan  # noqa: E402

REPORTS = Path(os.environ.get("LUZARIX_REPORTS") or Path(tempfile.gettempdir()) / "luzarix-reports")
GUEST = "/data/local/tmp/deqp"
COMMON = ("--deqp-surface-type=pbuffer --deqp-surface-width=256 --deqp-surface-height=256 "
          "--deqp-gl-config-name=rgba8888d24s8ms0 --deqp-log-images=disable --deqp-log-shader-sources=disable "
          "--deqp-visibility=hidden")   # a size keeps the surface small
PATTERNS = {"gles3": "dEQP-GLES3.functional.fbo.completeness.*,dEQP-GLES3.functional.state_query.integers.*",
            # Fences and the other sync objects (the guest driver's fence feedback, Mesa patch 0002): CTS 17_r3's
            # Vulkan case lists are per group files not fetched here, so the groups go by pattern.
            "vksync": "dEQP-VK.synchronization.basic.*,dEQP-VK.synchronization2.basic.*,"
                      "dEQP-VK.synchronization.smoke.*,dEQP-VK.api.external.fence.sync_fd.*,"
                      "dEQP-VK.api.object_management.*fence*,"
                      "dEQP-VK.synchronization.timeline_semaphore.wait_before_signal.*"}
SKIP_GROUPS = ("dEQP-VK.texture.compressed",)             # many cases, all the same code path
CHUNK = 40                                                # a list runs in chunks: one hung case costs one chunk
CASE_TIMEOUT = 150     # a case that runs longer is hung; the slowest seen are the YCbCr cases of
                       # api.info.image_format_properties2 (~40 s: thousands of synchronous format queries)
BLOCK = re.compile(r"#beginTestCaseResult (\S+)(.*?)(?=#endTestCaseResult|\Z)", re.DOTALL)
CURRENT = re.compile(r"^#beginTestCaseResult (\S+)", re.MULTILINE)   # the log is flushed per case, stdout is not
# Failures explained by the guest's gfxstream Vulkan driver (Mesa in the Android 17 image; fixed in newer Mesa): it
# zeroes the device / driver UUID and LUID in VkPhysicalDeviceIDProperties but not in VkPhysicalDeviceVulkan11Properties,
# leaves VkPhysicalDeviceDriverProperties empty (driverID 0), and does not announce batched inline uniform blocks, so
# the host hides `inlineUniformBlock` (mandatory since Vulkan 1.3) to keep descriptor updates correct.
GUEST_DRIVER = "guest gfxstream Vulkan driver of the image (older Mesa)"
KNOWN = {"dEQP-VK.api.driver_properties.driver_id_match":            # our driver: VK_DRIVER_ID_MESA_GFXSTREAM,
         GUEST_DRIVER + " / CTS 17_r3 older than VK_DRIVER_ID_MESA_GFXSTREAM",   # newer than CTS 17_r3's list
         "dEQP-VK.api.info.get_physical_device_properties2.properties.basic": GUEST_DRIVER,
         "dEQP-VK.api.info.vulkan1p2.property_extensions_consistency": GUEST_DRIVER,
         "dEQP-VK.info.device_mandatory_features": GUEST_DRIVER}


def parse_qpa(text: str) -> list[dict]:
    results = []
    for case, body in BLOCK.findall(text):
        status = re.search(r'StatusCode="([^"]+)"[^>]*>([^<]*)', body)
        results.append({"case": case, "status": status.group(1) if status else "NoResult",
                        "description": status.group(2).strip() if status else ""})
    return results


def caselist(path: Path, skip: tuple[str, ...] = ()) -> str:
    return "\n".join(line for line in path.read_text(encoding="utf-8").splitlines()
                     if line.strip() and not line.startswith(skip))


def run_once(device: SpikeDevice, name: str, selector: str, timeout: int) -> tuple[list[dict], str, float]:
    """One dEQP process: (results, exit line, seconds). It runs detached in the guest and is watched case by case:
    a case running longer than `CASE_TIMEOUT` (or the whole run longer than `timeout`) is killed and has no result."""
    log, out, status = (f"{GUEST}/{name}.{ext}" for ext in ("qpa", "out", "exit"))
    device.shell(f"rm -f {log} {out} {status}")
    command = (f"cd {GUEST} && ./deqp-binary64 --deqp-archive-dir={GUEST} {selector} --deqp-log-filename={log} "
               f"{COMMON} > {out} 2>&1; echo exit=$? > {status}")
    device.shell(f"setsid sh -c '{command}' < /dev/null > /dev/null 2>&1 &")
    started = time.time()
    case, case_started, exit_line = None, started, ""
    while not exit_line:
        time.sleep(3)
        state = device.shell(f"cat {status} 2>/dev/null; grep '^#beginTestCaseResult' {log} | tail -n 1", timeout=60)
        exit_line = next((line for line in state.splitlines() if line.startswith("exit=")), "")
        running = CURRENT.search(state)
        if running and running.group(1) != case:
            case, case_started = running.group(1), time.time()
        if not exit_line and (time.time() - case_started > CASE_TIMEOUT or time.time() - started > timeout):
            device.shell("pkill -9 deqp-binary64; sleep 2")
            exit_line = "timeout"
    seconds = round(time.time() - started, 1)
    with tempfile.TemporaryDirectory() as folder:
        local = Path(folder) / f"{name}.qpa"
        device.adb("pull", log, str(local))
        results = parse_qpa(local.read_text(encoding="utf-8", errors="replace")) if local.exists() else []
    return results, exit_line, seconds


def run_cases(device: SpikeDevice, name: str, cases: list[str], timeout: int) -> tuple[list[dict], float, list[str]]:
    """A case list in chunks; a case that hangs is recorded as `Timeout` and the chunk goes on after it."""
    results, exits, spent = [], [], 0.0
    with tempfile.TemporaryDirectory() as folder:
        for start in range(0, len(cases), CHUNK):
            pending = cases[start:start + CHUNK]
            while pending:
                local = Path(folder) / "chunk.txt"
                local.write_text("\n".join(pending) + "\n", encoding="utf-8", newline="\n")
                device.adb("push", str(local), f"{GUEST}/{name}.txt")
                got, exit_line, seconds = run_once(device, name, f"--deqp-caselist-file={GUEST}/{name}.txt", timeout)
                spent += seconds
                exits.append(exit_line)
                finished = [item for item in got if item["status"] != "NoResult"]
                results += finished
                done = {item["case"] for item in finished}
                if exit_line == "exit=0" or len(got) == len(finished):          # ended by itself, or nothing was running
                    break
                hung = next(item["case"] for item in got if item["status"] == "NoResult")
                results.append({"case": hung, "status": "Timeout" if exit_line == "timeout" else "Crash",
                                "description": f"no result ({exit_line})"})
                pending = [case for case in pending if case not in done and case != hung]
    return results, round(spent, 1), exits


def summary(results: list[dict], seconds: float, extra: dict) -> dict:
    ok = ("Pass", "NotSupported", "QualityWarning", "CompatibilityWarning")
    failures = [dict(item, known=KNOWN[item["case"]]) if item["case"] in KNOWN else item
                for item in results if item["status"] not in ok]
    return {"seconds": seconds, "cases": len(results), "statuses": dict(Counter(item["status"] for item in results)),
            "failures": failures[:60], "failures_total": len(failures),
            "failures_new": sum("known" not in item for item in failures), **extra}


def run_subset(device: SpikeDevice, name: str, package: str, selector: str, timeout: int) -> dict:
    results, exit_line, seconds = run_once(device, name, selector, timeout)
    return summary(results, seconds, {"package": package, "selector": selector, "exit": exit_line,
                                      "stdout_tail": device.shell(f"tail -n 6 {GUEST}/{name}.out").strip().splitlines()})


class Attached:
    """A device that is already running (e.g. `session.py`): only its ADB serial and its folder are used."""

    def __init__(self, serial: str, folder: str | None):
        self.serial, self.dir, self.boot_seconds = serial, Path(folder or tempfile.gettempdir()), None

    def adb(self, *args: str, timeout: float = 600) -> str:
        result = subprocess.run(ADB + ["-s", self.serial, *args], capture_output=True, text=True, timeout=timeout,
                                encoding="utf-8", errors="replace")
        return (result.stdout + result.stderr).strip()

    def shell(self, command: str, timeout: float = 600) -> str:
        return self.adb("shell", command, timeout=timeout)

    def start(self, boot_timeout: float) -> None:
        pass

    def stop(self) -> None:
        pass


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=("guest-cpu", "gpu", "host-cpu"), required=True)
    parser.add_argument("--crosvm")
    parser.add_argument("--image")
    parser.add_argument("--deqp", required=True, help="CtsDeqpTestCases folder of the CTS package")
    parser.add_argument("--subsets", default="vk,gles2,gles3")
    parser.add_argument("--timeout", type=int, default=900, help="seconds per subset")
    parser.add_argument("--keep", action="store_true")
    parser.add_argument("--serial", help="use a running device with this ADB serial instead of starting one")
    parser.add_argument("--device-dir", help="folder of the running device (`--serial`), for its tombstones")
    parser.add_argument("--guest-vulkan", type=Path, help="another guest Vulkan driver (.so) for this run (bind mount)")
    parser.add_argument("--tag", default="", help="suffix of the report name")
    args = parser.parse_args()
    root = Path(args.deqp)

    REPORTS.mkdir(parents=True, exist_ok=True)
    report: dict = {"mode": args.mode, "date": date.today().isoformat(), "deqp_binary": "deqp-binary64 of CTS 17_r3",
                    "subsets": {}}
    device = Attached(args.serial, args.device_dir) if args.serial else SpikeDevice(
        args.image, adb_port=6564, name=f"a9-deqp-{args.mode}", keep_disks=args.keep, crosvm=args.crosvm,
        graphics=args.mode)
    try:
        device.start(boot_timeout=420)
        report["boot_s"] = device.boot_seconds
        if args.guest_vulkan:
            report["guest_vulkan"] = use_guest_vulkan(device, args.guest_vulkan)
        device.shell("svc power stayon true; locksettings set-disabled true; input keyevent KEYCODE_WAKEUP")
        report["driver"] = {name: device.shell(f"getprop {name}") for name in
                            ("ro.hardware.vulkan", "ro.hardware.egl", "ro.boot.hardware.gltransport")}
        device.shell(f"mkdir -p {GUEST}")
        device.adb("push", str(root / "deqp-binary64"), f"{GUEST}/deqp-binary64", timeout=600)
        for folder in ("gles2", "gles3", "gles31", "vulkan"):
            device.adb("push", str(root / folder), f"{GUEST}/", timeout=600)
        device.shell(f"chmod 755 {GUEST}/deqp-binary64")
        lists = {"vk": caselist(root / "vk-incremental-deqp.txt", SKIP_GROUPS).splitlines(),
                 "gles2": caselist(root / "gles2-main-2025-03-01.txt").splitlines()}
        for name in args.subsets.split(","):
            if name in lists:
                results, seconds, exits = run_cases(device, name, lists[name], CHUNK * CASE_TIMEOUT)
                report["subsets"][name] = summary(results, seconds, {"listed": len(lists[name]), "exits": Counter(exits)})
            else:
                report["subsets"][name] = run_subset(device, name, name, f"--deqp-case={PATTERNS[name]}", args.timeout)
            print(name, report["subsets"][name]["cases"], report["subsets"][name]["statuses"], flush=True)
        events = device.shell("logcat -b events -d")
        report["anr"], report["crash"] = events.count("am_anr"), events.count("am_crash")
        report["tombstones"] = len(list(device.dir.glob("tombstones/*")))
    except BaseException as error:
        report["error"] = repr(error)
        raise
    finally:
        report["device_dir"] = str(device.dir)
        out = REPORTS / f"a9-deqp-{args.mode}-{report['date']}{'-' + args.tag if args.tag else ''}.json"
        out.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        print(f"report: {out}", flush=True)
        device.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
