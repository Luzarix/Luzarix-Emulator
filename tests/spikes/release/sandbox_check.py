# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Runs `setup_check.py` in the Windows Sandbox: a clean Windows 11 that is gone afterwards.

The sandbox gets read-only views of this repository, this Python, the setup and the release folder, and writes only
into `--results`. It cannot run Android (no virtualization inside), so it checks that this is said; everything else
of docs/releasing.md, step 5, is done there. Needs the Windows feature "Windows Sandbox".

A VPN that takes all traffic of this computer leaves the sandbox without the internet; the report says so. `--runtimes`
then brings what has to be downloaded from Microsoft (see `setup_check.py`).

`--through-host` gives it the internet when it has none of its own, behind a VPN with a kill switch: no network at all,
its connections are made here (host_way.py), with an address of this computer only from that one.

    python tests/spikes/release/sandbox_check.py --setup <setup.exe> --assets <assets> --results <folder>
        [--runtimes <folder>]
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path
from xml.sax.saxutils import escape

sys.path.insert(0, str(Path(__file__).resolve().parent))
from host_way import Carrier  # noqa: E402

REPO = Path(__file__).resolve().parents[3]
INSIDE = os.environ["SystemDrive"] + r"\check"  # its Windows is a copy of this one, on the same drive letter
SANDBOX = Path(os.environ["SystemRoot"]) / "System32" / "WindowsSandbox.exe"
# Windows asks a service of Microsoft about every file of an MSI package, which takes minutes in a sandbox.
QUICK_SETUPS = (r"reg add HKLM\SYSTEM\CurrentControlSet\Control\CI\Policy /v VerifiedAndReputablePolicyState /t REG_DWORD /d 0 /f"
                " >nul\r\nCiTool.exe -r <nul >nul 2>&1\r\n")
LEAST_FREE_GIB = 10  # the sandbox keeps its disk on the system drive


def configuration(folders: dict[str, Path], command: str, network: bool = True) -> str:
    """The sandbox: `folders` by their name inside, the last one writable, and what runs at its start."""
    mapped = "".join(
        f"<MappedFolder><HostFolder>{escape(str(folder))}</HostFolder><SandboxFolder>{INSIDE}\\{name}</SandboxFolder>"
        f"<ReadOnly>{str(name != 'results').lower()}</ReadOnly></MappedFolder>" for name, folder in folders.items())
    return (f"<Configuration><VGpu>Disable</VGpu><Networking>{'Enable' if network else 'Disable'}</Networking><MemoryInMB>6144</MemoryInMB>"
            f"<MappedFolders>{mapped}</MappedFolders>"
            f"<LogonCommand><Command>{escape(command)}</Command></LogonCommand></Configuration>")


def summary(report: dict) -> str:
    lines = [f"Windows {report['windows']}, {'with' if report.get('internet') else 'WITHOUT'} the internet, "
             f"{report['started']} to {report.get('ended', 'not ended')}"]
    for name, check in report["checks"].items():
        wrong = [text for text, held in check.get("expect", {}).items() if not held]
        lines.append(f"{'ok    ' if check['ok'] else 'FAILED'} {name} {check['seconds']} s "
                     f"{check.get('error', '')}{'; '.join(wrong)}")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("--setup", "--assets", "--results"):
        parser.add_argument(name, type=lambda text: Path(text).resolve(), required=True)
    parser.add_argument("--runtimes", type=lambda text: Path(text).resolve())
    parser.add_argument("--through-host", nargs="?", const="", metavar="ADDRESS")
    parser.add_argument("--reputation", action="store_true", help="with Windows' reputation check, minutes longer")
    parser.add_argument("--minutes", type=float, default=45)
    options = parser.parse_args()
    if not SANDBOX.exists():
        parser.error('the Windows feature "Windows Sandbox" is not switched on')
    if shutil.disk_usage(SANDBOX.anchor).free < LEAST_FREE_GIB << 30:
        parser.error(f"less than {LEAST_FREE_GIB} GiB free on {SANDBOX.anchor}")
    shutil.rmtree(options.results, ignore_errors=True)
    options.results.mkdir(parents=True)
    folders = {"python": Path(sys.base_prefix), "repository": REPO, "setup": options.setup.parent,
               "assets": options.assets}
    if options.runtimes:
        folders["runtimes"] = options.runtimes
    folders["results"] = options.results
    named = " ".join(f"--{name} {INSIDE}\\{name}" for name in ("assets", "runtimes", "results") if name in folders)
    carrier = None
    if options.through_host is not None:
        carrier = Carrier(options.results / "way", options.through_host)
        named += f" --way {INSIDE}\\results\\way"
    # The sandbox closes itself when the check is over: closing it ends the machine and frees its disk.
    script = (f"@echo off\r\n{'' if options.reputation else QUICK_SETUPS}{INSIDE}\\python\\python.exe -B "
              f"{INSIDE}\\repository\\tests\\spikes\\release\\setup_check.py "
              f"--setup {INSIDE}\\setup\\{options.setup.name} {named} --sandbox "
              f"> {INSIDE}\\results\\output.txt 2>&1\r\nshutdown /s /t 3\r\n")
    (options.results / "start.cmd").write_text(script, encoding="ascii", newline="")
    machine = options.results / "check.wsb"
    command = f"cmd.exe /c {INSIDE}\\results\\start.cmd"
    machine.write_text(configuration(folders, command, network=carrier is None), encoding="utf-8")
    subprocess.Popen([str(SANDBOX), str(machine)])
    report, file, ends = {}, options.results / "report.json", time.time() + options.minutes * 60
    while "ended" not in report and time.time() < ends:
        time.sleep(1)
        try:
            report = json.loads(file.read_text(encoding="utf-8"))
        except (OSError, ValueError):  # not there yet, or being written
            pass
    if carrier:
        carrier.close()
        report["carried"] = {"for": dict(carrier.carried), "refused": dict(carrier.refused)}
        if "checks" in report:
            file.write_text(json.dumps(report, indent=1, ensure_ascii=False), encoding="utf-8")
        print("connections made for the sandbox:", json.dumps(report["carried"]))
    if "checks" not in report:
        print(f"no report; see {options.results / 'output.txt'}")
        return 1
    print(summary(report))
    return int("ended" not in report or not all(check["ok"] for check in report["checks"].values()))


if __name__ == "__main__":
    sys.exit(main())
