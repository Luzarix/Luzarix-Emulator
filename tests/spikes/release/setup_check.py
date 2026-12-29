# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Installs, opens, fills, upgrades and removes the emulator as a person does, on a Windows that never had it.

`sandbox_check.py` starts it in the Windows Sandbox (docs/releasing.md, step 5). Without `--sandbox` it leaves out what
would change this computer for good (Microsoft's runtime, a second user): a rehearsal of the script itself, with a
setup built under another `--product`. `--assets` is a release folder signed with the rehearsal key.

With `--runtimes` it goes on without the internet too: it checks what is said when Microsoft's WebView2 and Visual C++
runtimes cannot be downloaded, then installs them from that folder (`webview2-x64.exe`, `vc_redist.x64.exe`).
With `--way` (host_way.py) it checks what is said without the internet, then opens that way and gets them from Microsoft.

    python tests/spikes/release/setup_check.py --setup <setup.exe> --assets <assets> --results <folder> --sandbox
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import secrets
import shutil
import socket
import subprocess
import sys
import time
import traceback
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import manager_desk as desk  # noqa: E402
from host_way import Entrance  # noqa: E402
from release_server import ReleaseServer, differing_files  # noqa: E402
from setup_desk import (  # noqa: E402
    MANAGER, NO, Installed, as_json, run_as, through_setup, wait, webview2)

FILES = {MANAGER, "luzd.exe", "luzctl.exe", "luzvm.exe", "uninstall.exe", "LICENSE.txt", "NOTICE.txt",
         "THIRD-PARTY-NOTICES.txt"}
IDENTIFIER = "com.luzarix.emulator"
VC_QUESTION, VC_DIALOG = "Visual C++ runtime", "Microsoft Visual C++ runtime needed"
NOTHING, OFFER = "Nothing to download yet", "Get what devices need"
CANCELLED = "Cancelled. What was downloaded is kept."
CARDS = ("Windows Hypervisor Platform is needed", "Switch on virtualization", "Restart Windows to finish")
DEVICE = "Setup check"
SLOW = 40e6  # bytes per second while a download is cancelled
MICROSOFT = "go.microsoft.com"  # where the setup and the Manager get Microsoft's runtimes
NO_WEBVIEW2 = "Check the internet connection and start the setup again"
VC_FAILED = "The download from Microsoft failed"


def reaches(host: str) -> bool:
    try:
        socket.create_connection((host, 443), 5).close()
        return True
    except OSError:
        return False


class Run:
    def __init__(self, options: argparse.Namespace):
        self.sandbox, self.shots = options.sandbox, options.results
        self.app = Installed(options.product, options.setup, options.hidden)
        self.server = ReleaseServer(options.assets)
        self.key = (options.assets / "REHEARSAL.pub").read_text(encoding="utf-8").strip()
        self.data = Path(os.environ.get("LUZD_DATA_DIR") or Path(os.environ["LOCALAPPDATA"]) / IDENTIFIER)
        self.config = Path(os.environ.get("LUZD_CONFIG_DIR") or Path(os.environ["APPDATA"]) / IDENTIFIER)
        self.had_runtime, self.runtimes = False, options.runtimes
        self.way = options.way
        # A new sandbox needs a moment; one with a way through its computer has no network at all.
        self.internet = not self.way and wait(lambda: reaches(MICROSOFT), 20, 1)
        self.page: desk.Page | None = None

    def open_way(self) -> bool:
        """From here on this Windows has the internet through the computer it runs on."""
        entrance = Entrance(self.way)
        entrance.use()
        self.internet = entrance.reaches(MICROSOFT)
        return self.internet

    def install(self, runtime: str, *arguments: str) -> int:
        """Microsoft's own installer from `--runtimes`."""
        return subprocess.run([str(self.runtimes / runtime), *arguments], timeout=600).returncode

    def shot(self, name: str) -> None:
        self.page.shot(self.shots / f"{name}.png")

    def says(self, *texts: str, limit: float = 60) -> bool:
        """Whether the Manager shows one of `texts` in time."""
        return wait(lambda: any(text in self.page.text() for text in texts), limit)

    def rows(self) -> list[dict]:
        """What `luzctl host check` finds wrong with this computer."""
        report = as_json(self.app.luzctl("--json", "host", "check")[1])
        return [row for row in report.get("checks", [report]) if row.get("status") != "ok"]

    def lacking(self) -> bool:
        """Whether devices cannot start on this Windows."""
        return any(row.get("status") == "blocker" for row in self.rows())


def without_internet(run: Run) -> dict:
    """A Windows without WebView2 and without the internet: the setup says what is missing and leaves nothing."""
    if run.internet or webview2():
        return {"note": f"internet: {run.internet}, WebView2: {webview2() or 'none'}", "expect": {}}
    code = run.app.silently()
    said = through_setup(run.app.start([str(run.app.setup)]), {}, run.shots)
    expect = {"a silent setup fails": code != 0, "says what to do": NO_WEBVIEW2 in said[-1],
              "nothing was installed": not run.app.entry()}
    if run.way:
        expect["Microsoft is reached through the computer"] = run.open_way()
    else:
        installed = run.install("webview2-x64.exe", "/silent", "/install") if run.runtimes else None
        expect["WebView2 from --runtimes"] = installed == 0 and bool(webview2())
    return {"code": code, "said": said, "webview2": webview2(), "expect": expect}


def silent_setup(run: Run) -> dict:
    """`/S`: asks nothing, installs everything of ours and nothing of Microsoft's; the uninstaller takes it all back."""
    fresh, before = not run.app.entry(), webview2()
    code = run.app.silently()
    files, entry, running = run.app.files(), run.app.entry(), run.app.running()
    run.had_runtime = run.app.runtime_ready()
    return {"code": code, "files": sorted(files), "entry": entry, "vc_runtime": run.had_runtime,
            "webview2": {"before": before, "after": webview2()}, "expect": {
        "it was not there before": fresh, "exit code 0": code == 0, "WebView2 is there": bool(webview2()), "every file": files == FILES,
        "listed with a version": bool(entry.get("DisplayVersion")), "nothing was started": running == [],
        "removed without a trace": run.app.remove()}}


def setup_in_a_window(run: Run) -> dict:
    """The pages, with "No" to the question about Microsoft's runtime."""
    said = through_setup(run.app.start([str(run.app.setup)]), {VC_QUESTION: NO}, run.shots)
    asked = [line for line in said if line.startswith("question: ")]
    return {"said": said, "expect": {
        "went to its end": bool(said) and "Completing" in said[-1], "every file": run.app.files() == FILES,
        "asks about the runtime when it is missing": len(asked) == int(not run.had_runtime)
        and all(VC_QUESTION in line for line in asked)}}


def first_start(run: Run) -> dict:
    """The Manager for the first time: Microsoft's runtime first, then that there is nothing to download yet."""
    run.page = run.app.open_manager()
    expect, notice = {}, ""
    if not run.had_runtime:
        expect["the missing runtime is said"] = run.says(VC_DIALOG)
        notice = run.page.text("[role=dialog]")
        run.shot("runtime-missing")
        expect["no service without it"] = "luzd.exe" not in run.app.running()
        if run.sandbox:
            run.page.click("Install", "[role=dialog]")
            if not run.internet:
                expect["a failed download is said"] = run.says(VC_FAILED)
                run.shot("runtime-failed")
                run.install("vc_redist.x64.exe", "/install", "/quiet", "/norestart")
                run.page = run.app.open_again()
            wait(lambda: VC_DIALOG not in run.page.text(), 300, 2)
            run.shot("runtime-installed")
        expect["it was installed"] = run.app.runtime_ready()
    expect["nothing to download is said"] = run.says(NOTHING, limit=90)
    text = run.page.text()
    run.shot("first-start")
    return {"notice": notice, "text": text, "console": run.page.errors, "expect": {
        **expect, "the address is named": "/latest/download/catalog.json" in text,
        "the installed service runs": "luzd.exe" in run.app.running(), "every text fits": run.page.cut_texts() == []}}


def virtualization(run: Run) -> dict:
    """What is said on a computer whose Windows cannot run devices; nothing is said on one that can."""
    rows, lacking = run.rows(), run.lacking()
    code, said = run.app.luzctl("devices", "list")
    return {"rows": rows, "devices": said, "expect": {
        "the service works": code == 0,
        "the card shows when devices cannot start": run.says(*CARDS, limit=15 if lacking else 2) == lacking}}


def downloads(run: Run) -> dict:
    """The offer of the first run: cancelled, taken up again, installed."""
    settings = {"download": {"source": run.server.source, "trusted_keys": [run.key]}}
    run.config.mkdir(parents=True, exist_ok=True)
    (run.config / "settings.json").write_text(json.dumps(settings), encoding="utf-8")
    run.page.click("Check again")
    offered = run.says(OFFER)
    run.shot("offer")
    run.server.bytes_per_second = SLOW
    run.page.click("Download ")
    run.says("Downloading ·")
    time.sleep(3)
    run.shot("downloading")
    run.page.click("Cancel", "[aria-label='First start']")
    cancelled = run.says(CANCELLED, limit=30)
    run.shot("cancelled")
    run.server.bytes_per_second = None
    began = time.time()
    wait(lambda: run.page.click("Try again", "[aria-label='First start']"), 30)
    gone = wait(lambda: not run.page.eval("!!document.querySelector(\"[aria-label='First start']\")"), 900, 2)
    seconds = round(time.time() - began)
    run.shot("downloaded")
    packs = [path.parent for path in run.data.glob("*/*/pack.json")]
    return {"seconds": seconds, "packs": [pack.name for pack in packs], "expect": {
        "the offer comes": offered, "a cancel is said": cancelled, "the card goes": gone,
        "the pack and the image are there": len(packs) == 2,
        "every file is right": all(differing_files(pack) == [] for pack in packs)}}


def start_a_device(run: Run) -> dict:
    """A device is made; where Windows cannot run it, the refusal says why."""
    image = next((run.data / "images").glob("*/pack.json")).parent.name
    made = run.app.luzctl("devices", "create", DEVICE, "--image", image)
    if not run.lacking():
        return {"made": made, "expect": {"made": made[0] == 0}, "note": "this computer can start it: other checks do"}
    code, said = run.app.luzctl("devices", "start", DEVICE, "--wait")
    return {"made": made, "said": said, "expect": {"made": made[0] == 0, "refused": code != 0,
                                                   "says why": "irtual" in said or "ypervisor" in said}}


def upgrade(run: Run) -> dict:
    """The setup over an open Manager and a running service: nothing old stays, nothing of the user's goes."""
    run.app.close_all()
    sizes = {name: (run.app.folder / name).stat().st_size for name in ("luzd.exe", "luzvm.exe", "luzctl.exe")}
    for name in sizes:
        with (run.app.folder / name).open("ab") as file:
            file.write(b"an older one")
    run.page = run.app.open_manager()
    served = wait(lambda: "luzd.exe" in run.app.running(), 60)
    code, left = run.app.silently(), run.app.running()
    replaced = {name: (run.app.folder / name).stat().st_size == size for name, size in sizes.items()}
    listed = run.app.luzctl("devices", "list")[1]
    return {"code": code, "replaced": replaced, "still_running": left, "expect": {
        "the service ran": served, "exit code 0": code == 0, "every program is the setup's": all(replaced.values()),
        "nothing old runs on": left == [], "the device is still there": DEVICE in listed}}


def removal(run: Run) -> dict:
    """The uninstaller with the service running: the programs go, the user's data stays."""
    run.app.luzctl("service", "status")
    removed = run.app.remove()
    kept = [path.name for path in (run.data / "devices").glob("*") if path.is_dir()]
    return {"kept": kept, "expect": {"the programs are gone": removed, "the devices stay": len(kept) == 1,
                                     "the settings stay": (run.config / "settings.json").is_file()}}


def plain_user(run: Run) -> dict:
    """A user without administrator rights installs, starts the service and removes it again."""
    name, word, public = "visitor", secrets.token_hex(5) + "aA1", Path(os.environ["PUBLIC"])
    setup, script, told = public / "setup.exe", public / "visit.cmd", public / "visit.txt"
    shutil.copy(run.app.setup, setup)
    folder = rf"%LOCALAPPDATA%\{run.app.product}"
    script.write_text("@echo off\n" + "\n".join((
        f'"{setup}" /S', "echo setup %errorlevel%", f'dir /b "{folder}"', f'"{folder}\\luzctl.exe" devices list',
        "echo service %errorlevel%", f'"{folder}\\luzctl.exe" service stop', f'"{folder}\\uninstall.exe" /S',
        "ping -n 8 127.0.0.1 >nul", f'if not exist "{folder}\\luzd.exe" echo removed')), encoding="ascii")
    subprocess.run(["net", "user", name, word, "/add"], capture_output=True, check=True)
    run_as(name, word, f"cmd.exe /c {script} > {told} 2>&1", public, 180)
    text = told.read_text(encoding="utf-8", errors="replace") if told.exists() else ""
    return {"text": text, "expect": {"installs": "setup 0" in text and all(file in text for file in FILES),
                                     "the service answers": "service 0" in text, "removed": "removed" in text}}


CHECKS = (without_internet, silent_setup, setup_in_a_window, first_start, virtualization, downloads, start_a_device, upgrade,
          removal)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("--setup", "--assets", "--results"):
        parser.add_argument(name, type=Path, required=True)
    parser.add_argument("--runtimes", type=Path, help="Microsoft's installers, for a Windows without the internet")
    parser.add_argument("--way", type=Path, help="the folder of a carrier (host_way.py), for a Windows without a network")
    parser.add_argument("--product", default="Luzarix Emulator")
    parser.add_argument("--sandbox", action="store_true", help="this Windows is thrown away afterwards")
    parser.add_argument("--hidden", action="store_true", help="every window on a desktop of its own")
    options = parser.parse_args()
    if options.sandbox == options.hidden:
        parser.error("--sandbox in the Windows Sandbox, --hidden on a computer that stays as it is")
    if options.hidden:
        held, token = desk.create_desktop(), desk.shell_token()  # noqa: F841 (the desktop lives as long as its handle)
        desk.shell_token = lambda: token
        desk.join_desktop()
    run = Run(options)
    if run.app.entry() or run.data.exists() and options.sandbox:
        parser.error(f"{options.product} is or was installed here")
    report: dict = {"windows": platform.version(), "started": time.strftime("%Y-%m-%d %H:%M"),
                    "checks": {}}
    for check in (*CHECKS, plain_user) if options.sandbox else CHECKS:
        began = time.time()
        try:
            found = check(run)
            found["ok"] = all(found["expect"].values())
        except Exception as error:  # the next check still says something
            found = {"ok": False, "error": f"{type(error).__name__}: {error}", "at": traceback.format_exc()[-900:]}
        found["seconds"] = round(time.time() - began, 1)
        report["checks"][check.__name__], report["internet"] = found, run.internet
        write(options.results, report)
    run.app.close_all()
    run.server.stop()
    report["ended"] = time.strftime("%Y-%m-%d %H:%M")
    write(options.results, report)
    return int(not all(check["ok"] for check in report["checks"].values()))


def write(results: Path, report: dict) -> None:
    (results / "report.json").write_text(json.dumps(report, indent=1, ensure_ascii=False), encoding="utf-8")


if __name__ == "__main__":
    sys.exit(main())
