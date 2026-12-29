# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The hands of `setup_check.py`: what Windows knows of the installed emulator, the pages of the setup, the Manager."""

from __future__ import annotations

import ctypes
import json
import os
import subprocess
import sys
import time
import winreg
from pathlib import Path

import psutil

sys.path.insert(0, str(Path(__file__).resolve().parent))
import manager_desk as desk  # noqa: E402
from manager_check import BROWSER, PORT  # noqa: E402

MANAGER = "luzarix-emulator-manager.exe"
UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
WEBVIEW2 = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
PRESS, GET_TEXT, CHECK, COMMAND = 0x00F5, 0x000D, 0x00F1, 0x0111  # BM_CLICK, WM_GETTEXT, BM_SETCHECK, WM_COMMAND
OK, NO = 1, 7  # the buttons of a message box; "Next" of the setup is 1 too
HIDDEN = 0x08000000  # CREATE_NO_WINDOW
WEBVIEW2_ARGUMENTS = r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"


def text_of(handle: int) -> str:
    words = ctypes.create_unicode_buffer(1024)
    desk.user32.SendMessageW(handle, GET_TEXT, 1024, words)
    return " ".join(words.value.split())


def pressed(window: int, button: int) -> None:
    desk.post(desk.user32.GetDlgItem(window, button), PRESS)


def webview2() -> str:
    """The version of Microsoft's WebView2 runtime, where the setup looks for it; empty when there is none."""
    for root, key in ((winreg.HKEY_LOCAL_MACHINE, rf"SOFTWARE\WOW6432Node\{WEBVIEW2}"),
                      (winreg.HKEY_CURRENT_USER, rf"SOFTWARE\{WEBVIEW2}")):
        try:
            with winreg.OpenKey(root, key) as found:
                return winreg.QueryValueEx(found, "pv")[0]
        except FileNotFoundError:
            pass
    return ""


class Installed:
    """The emulator as Windows lists it under `product`, and its programs."""

    def __init__(self, product: str, setup: Path, hidden: bool):
        self.product, self.setup, self.hidden = product, setup, hidden
        self.manager = None

    def entry(self) -> dict[str, str]:
        """The values of "Installed apps"; empty when it is not installed."""
        values = {}
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, rf"{UNINSTALL}\{self.product}") as key:
                for index in range(winreg.QueryInfoKey(key)[1]):
                    name, value, _ = winreg.EnumValue(key, index)
                    values[name] = str(value).strip('"')
        except FileNotFoundError:
            pass
        return values

    @property
    def folder(self) -> Path:
        return Path(self.entry().get("InstallLocation", "not-installed"))

    def files(self) -> set[str]:
        return {file.name for file in self.folder.iterdir()} if self.folder.is_dir() else set()

    def silently(self, limit: float = 600) -> int:
        """`/S` with the setup's own defaults: the exit code. The WebView2 runtime may have to be downloaded."""
        return subprocess.run([str(self.setup), "/S"], timeout=limit).returncode

    def remove(self, limit: float = 60) -> bool:
        """The uninstaller works in a copy of itself: it is over when the folder and the entry are gone."""
        folder, ends = self.folder, time.time() + limit
        subprocess.run([str(folder / "uninstall.exe"), "/S"], timeout=limit)
        while (folder.exists() or self.entry()) and time.time() < ends:
            time.sleep(0.5)
        return not folder.exists() and not self.entry()

    def luzctl(self, *words: str) -> tuple[int, str]:
        done = subprocess.run([str(self.folder / "luzctl.exe"), *words], capture_output=True, timeout=120,
                              creationflags=HIDDEN)
        return done.returncode, (done.stdout + done.stderr).decode("utf-8", "replace").strip()

    def runtime_ready(self) -> bool:
        """The answer the setup gets about Microsoft's Visual C++ runtime."""
        return subprocess.run([str(self.folder / MANAGER), "--check-vc-runtime"], timeout=30).returncode == 0

    def running(self) -> list[str]:
        """The programs that run from the installed folder."""
        names = []
        for process in psutil.process_iter(["exe", "name"]):
            if process.info["exe"] and Path(process.info["exe"]).parent == self.folder:
                names.append(process.info["name"])
        return sorted(names)

    def start(self, command: list[str], env: dict | None = None):
        """A program with windows: on the hidden desktop, or on the one the sandbox shows."""
        env = env or dict(os.environ)
        return desk.spawn(command, env) if self.hidden else subprocess.Popen(command, env=env)

    def open_manager(self) -> desk.Page:
        browser = f"--remote-debugging-port={PORT} {BROWSER}"
        env = dict(os.environ, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=browser)
        if not self.hidden:
            # The sandbox runs everything elevated, and an elevated web view leaves the variable out.
            with winreg.CreateKey(winreg.HKEY_LOCAL_MACHINE, WEBVIEW2_ARGUMENTS) as key:
                winreg.SetValueEx(key, MANAGER, 0, winreg.REG_SZ, browser)
        self.manager = self.start([str(self.folder / MANAGER)], env)
        return desk.Page(PORT)

    def open_again(self) -> desk.Page:
        self.manager.kill()
        self.manager.wait(10)
        return self.open_manager()

    def close_all(self) -> None:
        """The Manager first: it would start the service again."""
        if self.manager and self.manager.poll() is None:
            self.manager.kill()
        if not self.files():
            return
        self.luzctl("service", "stop", "--stop-devices")
        for _ in range(40):
            if not self.running():
                return
            time.sleep(0.25)


def through_setup(process, answers: dict[str, int], shots: Path, limit: float = 600) -> list[str]:
    """Goes through the pages of a setup as a person does, without starting the program at the end. `answers`: the
    button for a message box by words of its text. What the setup said, in order."""
    said: list[str] = []
    ends = time.time() + limit
    while process.poll() is None and time.time() < ends:
        time.sleep(0.5)
        every = desk.windows()
        for window in (w for w in every if w["class"] == "#32770" and not w["parent"] and w["visible"]):
            inside = [child for child in every if child["parent"] == window["handle"]]
            words = [text for child in inside if child["class"] == "Static" and child["visible"]
                     and (text := text_of(child["handle"]))]
            if len(inside) > 6:  # the setup itself; a message box has its icon, its text and up to three buttons
                turn_page(window["handle"], inside, words, said, shots)
            elif words and not words[0].startswith(("Please wait", "verifying")):
                said.append("question: " + " ".join(words))
                desk.picture(window["handle"], shots / f"setup-{len(said)}.png")
                button = next((b for part, b in answers.items() if part in said[-1]), OK)
                pressed(window["handle"], button)
                time.sleep(1)
    if process.poll() is None:
        said.append("did not end")
        process.kill()
    return said


def turn_page(window: int, inside: list[dict], words: list[str], said: list[str], shots: Path) -> None:
    next_button = desk.user32.GetDlgItem(window, 1)
    title = next((text for text in words if "Nullsoft" not in text), "")
    if not title or not desk.user32.IsWindowEnabled(next_button):
        if any("Aborted" in text for text in words):
            said.append("aborted: " + " ".join(words))
            pressed(window, 2)
        return
    if f"page: {title}" not in said:
        said.append(f"page: {title}")
        desk.picture(window, shots / f"setup-{len(said)}.png")
    for child in inside:
        if child["class"] == "Button" and text_of(child["handle"]).replace("&", "").startswith("Run "):
            desk.user32.SendMessageW(child["handle"], CHECK, 0, 0)
    # Not a click: the last page takes none while another window is the active one.
    desk.post(window, COMMAND, 1, next_button)


def run_as(name: str, word: str, command: str, folder: Path, limit: float) -> None:
    """`command` as another user of this Windows, with that user's own profile and environment."""
    startup, made = desk.Startup(cb=ctypes.sizeof(desk.Startup)), (ctypes.c_void_p * 3)()
    with_profile, no_window = 1, 0x08000000
    line = ctypes.create_unicode_buffer(command)
    if not desk.advapi32.CreateProcessWithLogonW(name, ".", word, with_profile, None, line, no_window, None, str(folder),
                                                 ctypes.byref(startup), made):
        raise ctypes.WinError(ctypes.get_last_error())
    process = desk.Process(made[0], 0)
    try:
        process.wait(limit)
    except subprocess.TimeoutExpired:
        process.kill()


def wait(condition, limit: float, step: float = 0.5) -> bool:
    ends = time.time() + limit
    while time.time() < ends:
        if condition():
            return True
        time.sleep(step)
    return bool(condition())


def as_json(text: str) -> dict:
    try:
        return json.loads(text)
    except ValueError:
        return {"text": text}
