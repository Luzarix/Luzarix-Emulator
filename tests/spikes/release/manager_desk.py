# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A hidden Windows desktop for `manager_check.py`: the Manager runs there, so no window of it can be seen or take
the focus. Its web views are driven over DevTools, its native screen by posted messages; `PrintWindow` pictures a
window. Nothing here touches the real mouse or keyboard."""

from __future__ import annotations

import base64
import ctypes
import json
import subprocess
import time
import urllib.request
from ctypes import wintypes
from pathlib import Path

import websocket  # websocket-client

DESKTOP = "luzarix-manager-check"
user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
advapi32 = ctypes.WinDLL("advapi32", use_last_error=True)
user32.CreateDesktopW.restype = user32.OpenDesktopW.restype = wintypes.HANDLE
user32.SetThreadDesktop.argtypes = [wintypes.HANDLE]
ENUM = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)


def create_desktop():
    """Lives as long as the handle: the caller keeps it."""
    return user32.CreateDesktopW(DESKTOP, None, None, 0, 0x10000000, None)


def join_desktop() -> None:
    """Moves this thread to the desktop, so that its windows can be listed, pictured and messaged."""
    handle = user32.OpenDesktopW(DESKTOP, 0, False, 0x10000000)
    if not handle or not user32.SetThreadDesktop(handle):
        raise OSError(f"cannot join {DESKTOP}: {ctypes.get_last_error()}")


class Startup(ctypes.Structure):
    _fields_ = ([("cb", wintypes.DWORD), ("lpReserved", wintypes.LPWSTR), ("lpDesktop", wintypes.LPWSTR),
                 ("lpTitle", wintypes.LPWSTR)]
                + [(name, wintypes.DWORD) for name in ("x", "y", "w", "h", "cx", "cy", "fill", "dwFlags")]
                + [("wShowWindow", wintypes.WORD), ("cbReserved2", wintypes.WORD), ("lpReserved2", ctypes.c_void_p),
                   ("hStdInput", wintypes.HANDLE), ("hStdOutput", wintypes.HANDLE), ("hStdError", wintypes.HANDLE)])


class Process:
    """A started program: its PID, whether it ended, and the means to end it."""

    def __init__(self, handle: int, pid: int):
        self.handle, self.pid = wintypes.HANDLE(handle), pid

    def poll(self) -> int | None:
        return None if kernel32.WaitForSingleObject(self.handle, 0) else 0

    def wait(self, timeout: float) -> None:
        if kernel32.WaitForSingleObject(self.handle, int(timeout * 1000)):
            raise subprocess.TimeoutExpired(str(self.pid), timeout)

    def kill(self) -> None:
        kernel32.TerminateProcess(self.handle, 1)


def shell_token() -> wintypes.HANDLE:
    """A primary token of the user's shell: the same user, not elevated."""
    pid, token, copy = wintypes.DWORD(), wintypes.HANDLE(), wintypes.HANDLE()
    user32.GetShellWindow.restype = wintypes.HWND
    user32.GetWindowThreadProcessId(user32.GetShellWindow(), ctypes.byref(pid))
    kernel32.OpenProcess.restype = wintypes.HANDLE
    shell = wintypes.HANDLE(kernel32.OpenProcess(0x1000, False, pid.value))
    if not (advapi32.OpenProcessToken(shell, 0x0002, ctypes.byref(token))
            and advapi32.DuplicateTokenEx(token, 0x02000000, None, 2, 1, ctypes.byref(copy))):
        raise ctypes.WinError(ctypes.get_last_error())
    return copy


def windowless(program: str) -> str:
    """`program`, or for a console one a copy beside it (`*.windowless.exe`) marked as a windows program."""
    data = bytearray(Path(program).read_bytes())
    subsystem = int.from_bytes(data[0x3C:0x40], "little") + 0x5C
    if data[subsystem] != 3:
        return program
    data[subsystem] = 2
    copy = Path(program).with_suffix(".windowless.exe")
    if not copy.exists() or copy.read_bytes() != data:
        copy.write_bytes(data)
    return str(copy)


def spawn(command: list[str], env: dict) -> Process:
    """A program whose windows open on the hidden desktop; its children inherit it. `subprocess` cannot do this: it
    drops `STARTUPINFO.lpDesktop`, and the windows would open on the user's desktop."""
    startup = Startup(cb=ctypes.sizeof(Startup), lpDesktop=f"WinSta0\\{DESKTOP}")
    elevated = bool(ctypes.windll.shell32.IsUserAnAdmin())
    made = (ctypes.c_void_p * 3)()  # process handle, thread handle, the two ids
    # An elevated parent may carry "run as administrator" to its children in this variable.
    env = {key: value for key, value in env.items() if not (elevated and key.upper() == "__COMPAT_LAYER")}
    block = ctypes.create_unicode_buffer("".join(f"{key}={env[key]}\0" for key in sorted(env, key=str.upper)))
    line = ctypes.create_unicode_buffer(subprocess.list2cmdline(command))
    if elevated:
        # An elevated web view restarts itself without the elevation on the user's desktop and then refuses the window
        # of this one, so the programs run as the user's shell does. The call gives no way to refuse a console:
        # a console program gets a copy of itself that is not one.
        line = ctypes.create_unicode_buffer(subprocess.list2cmdline([windowless(command[0]), *command[1:]]))
        ok = advapi32.CreateProcessWithTokenW(shell_token(), 0, None, line, 0x400, block, None,
                                              ctypes.byref(startup), made)
    else:
        # CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT
        ok = kernel32.CreateProcessW(None, line, None, None, False, 0x08000400, block, None, ctypes.byref(startup), made)
    if not ok:
        raise ctypes.WinError(ctypes.get_last_error())
    ids = ctypes.cast(ctypes.byref(made, 2 * ctypes.sizeof(ctypes.c_void_p)), ctypes.POINTER(wintypes.DWORD))
    return Process(made[0], ids[0])


def windows(pid: int = 0) -> list[dict]:
    """Every window of the desktop (of `pid`), children included; `join_desktop` first."""
    found: list[dict] = []

    def one(handle, parent):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(handle, ctypes.byref(owner))
        name, title, rect = ctypes.create_unicode_buffer(128), ctypes.create_unicode_buffer(128), wintypes.RECT()
        user32.GetClassNameW(handle, name, 128)
        user32.GetWindowTextW(handle, title, 128)
        user32.GetWindowRect(handle, ctypes.byref(rect))
        if not pid or owner.value == pid:
            found.append({"handle": handle, "class": name.value, "title": title.value, "parent": parent,
                          "rect": (rect.left, rect.top, rect.right, rect.bottom),
                          "visible": bool(user32.IsWindowVisible(handle))})
        return True

    top = ENUM(lambda handle, _: one(handle, 0))
    desktop = user32.OpenDesktopW(DESKTOP, 0, False, 0x10000000)
    user32.EnumDesktopWindows(desktop, top, 0)
    for window in list(found):
        child = ENUM(lambda handle, _, above=window["handle"]: one(handle, above))
        user32.EnumChildWindows(window["handle"], child, 0)
    return found


def post(handle: int, message: int, wparam: int = 0, lparam: int = 0) -> None:
    user32.PostMessageW(wintypes.HWND(handle), message, wintypes.WPARAM(wparam), wintypes.LPARAM(lparam))


def picture(handle: int, path: Path) -> tuple[int, int]:
    """The window with its children as `PrintWindow` gives it."""
    from PIL import Image

    rect = wintypes.RECT()
    user32.GetWindowRect(wintypes.HWND(handle), ctypes.byref(rect))
    width, height = rect.right - rect.left, rect.bottom - rect.top
    user32.GetWindowDC.restype = gdi32.CreateCompatibleDC.restype = wintypes.HANDLE
    gdi32.CreateCompatibleBitmap.restype = wintypes.HANDLE
    screen = wintypes.HANDLE(user32.GetWindowDC(wintypes.HWND(handle)))
    memory = wintypes.HANDLE(gdi32.CreateCompatibleDC(screen))
    bitmap = wintypes.HANDLE(gdi32.CreateCompatibleBitmap(screen, width, height))
    gdi32.SelectObject(memory, bitmap)
    user32.PrintWindow(wintypes.HWND(handle), memory, 2)
    info = (ctypes.c_uint32 * 10)(40, width, ctypes.c_uint32(-height).value, 1 | 32 << 16)
    pixels = ctypes.create_string_buffer(width * height * 4)
    gdi32.GetDIBits(memory, bitmap, 0, height, pixels, info, 0)
    gdi32.DeleteObject(bitmap)
    gdi32.DeleteDC(memory)
    user32.ReleaseDC(wintypes.HWND(handle), screen)
    Image.frombuffer("RGBA", (width, height), pixels, "raw", "BGRA", 0, 1).convert("RGB").save(path)
    return width, height


class Page:
    """One web view over DevTools; `errors` collects what its console and exceptions said."""

    def __init__(self, port: int, label: str = "main", limit: float = 60):
        ends = time.time() + limit
        self.errors: list[str] = []
        while True:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=5) as answer:
                    targets = [item for item in json.load(answer) if item["type"] == "page"]
                for target in targets:
                    self.socket = websocket.create_connection(target["webSocketDebuggerUrl"], timeout=30,
                                                              suppress_origin=True)
                    self.number = 0
                    if self.eval("window.__TAURI_INTERNALS__.metadata.currentWindow.label").startswith(label):
                        self.call("Runtime.enable")
                        self.call("Log.enable")
                        return
                    self.socket.close()
            except (OSError, websocket.WebSocketException, RuntimeError):
                pass
            if time.time() > ends:
                raise TimeoutError(f"no page {label!r} on port {port}")
            time.sleep(1)

    def call(self, method: str, params: dict | None = None):
        self.number += 1
        self.socket.send(json.dumps({"id": self.number, "method": method, "params": params or {}}))
        while True:
            answer = json.loads(self.socket.recv())
            self.note(answer)
            if answer.get("id") == self.number:
                if "error" in answer:
                    raise RuntimeError(f"{method}: {answer['error']}")
                return answer["result"]

    def note(self, event: dict) -> None:
        params = event.get("params", {})
        if event.get("method") == "Runtime.exceptionThrown":
            details = params["exceptionDetails"]
            self.errors.append(str(details.get("exception", {}).get("description", details.get("text")))[:300])
        elif event.get("method") == "Runtime.consoleAPICalled" and params["type"] in ("error", "warning", "assert"):
            self.errors.append(" ".join(str(a.get("value", a.get("description"))) for a in params["args"])[:300])
        elif event.get("method") == "Log.entryAdded" and params["entry"]["level"] == "error":
            self.errors.append(params["entry"]["text"][:300])

    def eval(self, script: str):
        result = self.call("Runtime.evaluate", {"expression": script, "returnByValue": True, "awaitPromise": True})
        if "exceptionDetails" in result:
            raise RuntimeError(str(result["exceptionDetails"].get("exception", {}).get("description"))[:300])
        return result["result"].get("value")

    def invoke(self, command: str, args: dict | None = None):
        """A command of the Manager, as its interface calls it."""
        return self.eval(f"window.__TAURI_INTERNALS__.invoke({json.dumps(command)}, {json.dumps(args or {})})")

    def click(self, text: str, within: str = "body") -> bool:
        """A button, tab, menu item or switch by its text or label, clicked as the browser would."""
        script = """((text, within) => {
          const all = [...document.querySelectorAll(within + ' :is(button,[role=menuitem],[role=radio],label,a)')];
          const name = e => (e.getAttribute('aria-label') || e.innerText || '').trim();
          const found = all.find(e => name(e) === text) || all.find(e => name(e).startsWith(text));
          if (!found) return null;
          found.scrollIntoView({block: 'nearest'});
          const r = found.getBoundingClientRect();
          return [r.x + r.width / 2, r.y + r.height / 2];
        })(%s, %s)""" % (json.dumps(text), json.dumps(within))
        point = self.eval(script)
        if point is None:
            return False
        for kind in ("mousePressed", "mouseReleased"):
            self.call("Input.dispatchMouseEvent", {"type": kind, "x": point[0], "y": point[1], "button": "left",
                                                   "clickCount": 1})
        time.sleep(0.8)
        return True

    def key(self, key: str, code: int) -> None:
        for kind in ("keyDown", "keyUp"):
            self.call("Input.dispatchKeyEvent", {"type": kind, "key": key, "windowsVirtualKeyCode": code})
        time.sleep(0.5)

    def text(self, selector: str = "body") -> str:
        return self.eval(f"document.querySelector({json.dumps(selector)})?.innerText ?? ''")

    def shot(self, path: Path) -> None:
        data = self.call("Page.captureScreenshot", {"format": "png"})["data"]
        path.write_bytes(base64.b64decode(data))

    def cut_texts(self) -> list[str]:
        """Elements whose own text does not fit (cut off with or without an ellipsis)."""
        return self.eval("""[...document.querySelectorAll('body *')].filter(e => e.childElementCount === 0
          && e.innerText && e.clientWidth > 1 && (e.scrollWidth > e.clientWidth + 1
          || (getComputedStyle(e).overflow !== 'visible' && e.scrollHeight > e.clientHeight + 2)))
          .map(e => e.innerText.slice(0, 80))""")


def answer_dialog(pid: int, path: str, limit: float = 15) -> bool:
    """Types `path` into the file dialog a program opened and presses its default button; `join_desktop` first."""
    ends = time.time() + limit
    while time.time() < ends:
        for window in windows(pid):
            if window["class"] != "#32770" or not window["visible"]:
                continue
            time.sleep(1)
            fields = [w for w in windows(pid) if w["class"] == "Edit" and w["visible"]]
            if fields:
                text = ctypes.create_unicode_buffer(path)
                user32.SendMessageW(wintypes.HWND(fields[-1]["handle"]), 0x000C, None, text)
            button = user32.GetDlgItem(wintypes.HWND(window["handle"]), 1)
            post(button, 0x00F5)
            return True
        time.sleep(0.5)
    return False
