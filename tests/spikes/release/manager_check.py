# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The Emulator Manager (a debug build) with a service of its own, on a hidden desktop.

    python tests/spikes/release/manager_check.py up --work FOLDER --manager EXE --programs FOLDER
        [--pack FOLDER --images FOLDER] [--settings FILE] [--minutes 30]
    python tests/spikes/release/manager_check.py pages --work FOLDER

`up` starts `luzd` (own endpoint, data and settings) and the Manager and keeps the desktop until its minutes are
over or `FOLDER/stop` appears; without `--pack` and `--images` the service is empty (the first run). The user's
profile folder of the Manager is `FOLDER/profile`, so the owner's Manager and service are left alone.
`pages` (after `up` with a pack and images) opens every page, the create dialog and a device's settings; it writes
screenshots and `report-pages.json`; exit code 1 when a check failed. No window can be seen, nothing takes the focus,
no real mouse or keyboard."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import manager_desk as desk  # noqa: E402
import manager_views  # noqa: E402

ENDPOINT = r"\\.\pipe\luzarix-emulator-v2-manager"
PORT = 9461
# A hidden desktop looks covered to the web view: without the last three it stops drawing and pictures of it never
# come. An elevated test also needs the first one: the browser would restart without the elevation on the user's
# desktop, and the window would fail with "Invalid window handle".
BROWSER = ("--do-not-de-elevate --disable-backgrounding-occluded-windows --disable-renderer-backgrounding "
           "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion")


def environment(work: Path, programs: Path) -> dict:
    profile = work / "profile"
    # The file dialogs of the Manager complain when a folder of the user's profile is missing.
    for part in ("AppData/Roaming/com.luzarix.emulator", "AppData/Local/com.luzarix.emulator", "temp", "Desktop",
                 "Documents", "Downloads"):
        (profile / part).mkdir(parents=True, exist_ok=True)
    return dict(os.environ, USERPROFILE=str(profile), TEMP=str(profile / "temp"), TMP=str(profile / "temp"),
                LUZD_DATA_DIR=str(profile / "AppData/Local/com.luzarix.emulator"),
                LUZD_CONFIG_DIR=str(profile / "AppData/Roaming/com.luzarix.emulator"), LUZD_ENDPOINT=ENDPOINT,
                LUZD_EXE=str(programs / "luzd.exe"), LUZARIX_MANAGER_DEBUG_PORT=str(PORT),
                LUZARIX_MANAGER_DEBUG_ARGS=BROWSER)


def up(options: argparse.Namespace) -> int:
    work = options.work
    env = environment(work, options.programs)
    settings = {"runtime_exe": str(options.programs / "luzvm.exe")}
    if options.pack:
        settings["crosvm"] = str(options.pack / "crosvm.exe")
    if options.images:
        settings["images_dir"] = str(options.images)
    if options.settings:
        settings.update(json.loads(options.settings.read_text(encoding="utf-8")))
    (Path(env["LUZD_CONFIG_DIR"]) / "settings.json").write_text(json.dumps(settings), encoding="utf-8")
    (work / "stop").unlink(missing_ok=True)
    held = desk.create_desktop()
    service = desk.spawn([str(options.programs / "luzd.exe"), "--quiet-ms", "1800000"], env)
    time.sleep(1)
    manager = desk.spawn([str(options.manager)], env)
    (work / "up.json").write_text(json.dumps({"manager": manager.pid, "luzd": service.pid}), encoding="utf-8")
    print(f"up: luzd {service.pid}, manager {manager.pid}", flush=True)
    ends = time.time() + options.minutes * 60
    while time.time() < ends and not (work / "stop").exists() and manager.poll() is None:
        time.sleep(1)
    close(manager, env)
    try:
        service.wait(5)
    except subprocess.TimeoutExpired:
        service.kill()
    del held
    return 0


def close(manager: desk.Process, env: dict) -> None:
    """WM_CLOSE to the manager window (it stops its devices), then the service is asked to end."""
    if manager.poll() is None:
        desk.join_desktop()
        for window in desk.windows(manager.pid):
            if not window["parent"] and window["title"] == "Luzarix Emulator":
                desk.post(window["handle"], 0x0010)
        try:
            manager.wait(60)
        except subprocess.TimeoutExpired:
            manager.kill()
    sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "clients" / "python"))
    from luzarix_emulator import ApiError, Client

    os.environ["LUZD_ENDPOINT"] = env["LUZD_ENDPOINT"]
    try:
        client = Client.connect("manager-check/1", start=False, timeout=10)
        client.call("service.shutdown", {"stop_devices": True})
    except (ApiError, OSError) as error:
        print(f"service: {error}")


def run(options: argparse.Namespace) -> int:
    shots = options.work / "shots"
    shots.mkdir(exist_ok=True)
    report: dict = {"checks": {}}
    page = desk.Page(PORT)
    manager_views.pages(page, shots, report["checks"])
    report["console"] = page.errors
    text = json.dumps(report, indent=1, ensure_ascii=False)
    (options.work / "report-pages.json").write_text(text, encoding="utf-8")
    print(text)
    return int(bool(page.errors) or not all(check["ok"] for check in report["checks"].values()))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("what", choices=("up", "pages"))
    for name in ("--work", "--manager", "--programs", "--pack", "--images"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--settings", type=Path, help="more members of settings.json, such as a download source")
    parser.add_argument("--minutes", type=float, default=30)
    options = parser.parse_args()
    if not options.work:
        parser.error("--work is needed")
    options.work.mkdir(parents=True, exist_ok=True)
    return up(options) if options.what == "up" else run(options)


if __name__ == "__main__":
    sys.exit(main())
