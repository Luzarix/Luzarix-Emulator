# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A client of the service API ``lea/1`` (``docs/api.md``): connects to the user's ``luzd`` (starting it when it
does not run), opens the session, and hands out answers and events. Thread-safe: calls may come from any thread.
"""

from __future__ import annotations

import itertools
import json
import logging
import os
import queue
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import Any, Callable, Dict, Iterable, Optional, Tuple, Union

from luzarix_emulator import link as websocket
from luzarix_emulator.downloads import Downloads
from luzarix_emulator.errors import ApiError

API_VERSION = "1.9"
# Every version this client speaks, oldest first; the service picks the highest it has.
API_VERSIONS = tuple(f"1.{minor}" for minor in range(10))
CALL_TIMEOUT = 120.0
# Methods that copy a device's disk or memory, unpack a package, boot an image or record a trace: minutes on a slow disk.
# Checks of proxies wait for one another, and a rotation for the provider.
LONG_CALL_TIMEOUT = 1200.0
LONG_CALLS = frozenset({"devices.create", "devices.clone", "host.check", "images.import", "layers.add",
                        "layers.refresh", "devices.diagnose", "devices.suspend", "snapshots.save", "snapshots.load",
                        "proxies.check", "proxies.rotate"})
_BY_METHOD: Any = object()
START_WAIT = 10.0
_POLL = 0.002
# Windows: no console, a process group of its own; no inherited handle beyond the null stdio.
_DETACHED = 0x00000008 | 0x00000200 | 0x08000000

Event = Tuple[str, Dict[str, Any]]


def endpoint() -> str:
    """The user's service endpoint: ``LUZD_ENDPOINT``, else the named pipe of this user."""
    from luzarix_emulator import pipe  # Windows only; the network needs none of it

    return os.environ.get("LUZD_ENDPOINT") or rf"\\.\pipe\luzarix-emulator-{pipe.user_sid()}"


class Client(Downloads):
    def __init__(self, connection: Any, on_event: Optional[Callable[[str, Dict[str, Any]], None]] = None):
        self._pipe = connection
        self._on_event = on_event
        self._listeners: "list[Callable[[str, Dict[str, Any]], None]]" = []
        self._outgoing: "queue.Queue[bytes]" = queue.Queue()
        self._pending: Dict[int, Dict[str, Any]] = {}
        self._lock = threading.Lock()
        self._ids = itertools.count(1)
        self._tag = f"py-{os.getpid():x}-{time.time_ns():x}"
        self.events: "queue.Queue[Event]" = queue.Queue()
        self.closed = threading.Event()
        self.hello: Dict[str, Any] = {}
        threading.Thread(target=self._loop, name="luzarix-emulator", daemon=True).start()

    @classmethod
    def connect(cls, client: str, events: Iterable[str] = (), luzd: Optional[Path] = None, start: bool = True,
                timeout: float = 2.0, on_event: Optional[Callable[[str, Dict[str, Any]], None]] = None) -> "Client":
        """Connects as ``client`` (``name/version``) and listens to ``events``. When nothing answers and ``start``
        is set, starts ``luzd`` (``luzd``, else ``LUZD_EXE``, else ``luzd`` on the PATH) and waits for it."""
        from luzarix_emulator import pipe

        name = endpoint()
        connection = pipe.connect(name, timeout)
        if connection is None and start:
            _start_service(luzd)
            connection = pipe.connect(name, START_WAIT)
        if connection is None:
            raise ApiError("transport", f"the emulator service does not answer at {name}")
        return cls._open(connection, client, events, on_event)

    @classmethod
    def connect_network(cls, client: str, address: str, token: str,
                        certificate_file: Optional[Union[str, Path]] = None, certificate_sha256: Optional[str] = None,
                        events: Iterable[str] = (), timeout: float = 10.0,
                        on_event: Optional[Callable[[str, Dict[str, Any]], None]] = None) -> "Client":
        """The same client for a service on the network at ``address`` (``host:port``) with a ``token``. Trusts the
        certificate in ``certificate_file``, or the one with ``certificate_sha256``; with neither, the usual
        authorities. Needs the package ``websockets``; starts nothing."""
        link = websocket.connect(address, token, certificate_file, certificate_sha256, timeout)
        return cls._open(link, client, events, on_event)

    @classmethod
    def _open(cls, connection: Any, client: str, events: Iterable[str],
              on_event: Optional[Callable[[str, Dict[str, Any]], None]]) -> "Client":
        instance = cls(connection, on_event)
        try:
            instance.hello = instance.call("session.hello", {"client": client, "versions": list(API_VERSIONS),
                                                             "events": list(events)})
        except ApiError:
            instance.close()
            raise
        return instance

    @property
    def rights(self) -> Optional[str]:
        """What the token of a network connection allows: ``view``, ``control`` or ``manage``; None over the pipe."""
        return self.hello.get("rights")

    def may(self, method: str) -> bool:
        """Whether the service has ``method`` and lets this client call it."""
        return method in self.hello["methods"]

    def call(self, method: str, params: Optional[Dict[str, Any]] = None, request_id: Optional[str] = None,
             timeout: Optional[float] = _BY_METHOD) -> Any:
        """Calls ``method`` and returns its result; raises ``ApiError``. ``timeout`` None waits for the answer; not
        given: two minutes, twenty for ``LONG_CALLS``."""
        if timeout is _BY_METHOD:
            timeout = LONG_CALL_TIMEOUT if method in LONG_CALLS else CALL_TIMEOUT
        if self.closed.is_set():
            raise self._ended()
        call_id = next(self._ids)
        request: Dict[str, Any] = {"jsonrpc": "2.0", "id": call_id, "method": method,
                                   "request_id": request_id or f"{self._tag}-{call_id}"}
        if params is not None:
            request["params"] = params
        waiter: Dict[str, Any] = {"done": threading.Event()}
        with self._lock:
            self._pending[call_id] = waiter
        self._outgoing.put((json.dumps(request) + "\n").encode())
        if not waiter["done"].wait(timeout):
            with self._lock:
                self._pending.pop(call_id, None)
            raise ApiError("timeout", f"{method}: no answer in {timeout:.0f} s")
        answer = waiter.get("answer")
        if answer is None:
            raise self._ended()
        if "error" in answer:
            error = answer["error"]
            data = error.get("data") or {}
            raise ApiError(data.get("kind", "internal_error"), error.get("message", "error"), data.get("detail"))
        return answer.get("result")

    def _ended(self) -> ApiError:
        return getattr(self._pipe, "reason", None) or ApiError("transport", "the connection ended")

    def next_event(self, timeout: Optional[float] = None) -> Optional[Event]:
        """The next event, waiting up to ``timeout``; None when none came."""
        try:
            return self.events.get(timeout=timeout)
        except queue.Empty:
            return None

    def close(self) -> None:
        self.closed.set()

    def _loop(self) -> None:
        buffer = b""
        while not self.closed.is_set():
            busy = False
            while not self._outgoing.empty():
                if not self._pipe.write(self._outgoing.get_nowait()):
                    self.closed.set()
                busy = True
            waiting = self._pipe.available()
            if waiting < 0:
                break
            if waiting:
                buffer += self._pipe.read(waiting)
                *lines, buffer = buffer.split(b"\n")
                for line in lines:
                    self._dispatch(line)
                busy = True
            if not busy:
                time.sleep(_POLL)
        self.closed.set()
        self._pipe.close()
        with self._lock:
            for waiter in self._pending.values():
                waiter["done"].set()
            self._pending.clear()

    def _dispatch(self, line: bytes) -> None:
        try:
            message = json.loads(line)
        except ValueError:
            return
        if "id" in message and message["id"] is not None:
            with self._lock:
                waiter = self._pending.pop(message["id"], None)
            if waiter is not None:
                waiter["answer"] = message
                waiter["done"].set()
        elif "method" in message:
            params = message.get("params") or {}
            self.events.put((message["method"], params))
            handlers = [self._on_event] if self._on_event is not None else []
            for handler in handlers + list(self._listeners):
                try:
                    handler(message["method"], params)
                except Exception:  # a caller's handler must not end the connection's thread
                    logging.getLogger(__name__).exception("event handler failed")


def _start_service(luzd: Optional[Path]) -> None:
    program = luzd or (Path(os.environ["LUZD_EXE"]) if os.environ.get("LUZD_EXE") else None)
    if program is None:
        found = shutil.which("luzd")
        program = Path(found) if found else None
    if program is None or not program.is_file():
        raise ApiError("transport", "the emulator service luzd is not installed (LUZD_EXE)")
    flags = _DETACHED if sys.platform == "win32" else 0
    # `--background`: the service leaves this program's process tree, so its end does not take the devices along.
    subprocess.Popen([str(program), "--background"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                     stderr=subprocess.DEVNULL, close_fds=True, creationflags=flags)
