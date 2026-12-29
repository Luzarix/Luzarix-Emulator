# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""
LVMP client for the spikes: JSON-RPC 2.0 lines over a device's named pipe (``\\\\.\\pipe\\luzarix-vm-<uuid>``,
contract ``docs/lvmp.md``).

One reader thread polls the pipe (a blocked ReadFile would hold back writes on the same handle), resolves pending
calls by ``id`` and hands notifications to the listener. Calls are blocking.
"""

from __future__ import annotations

import ctypes
import itertools
import json
import threading
import time
import uuid
from ctypes import wintypes
from typing import Any, Callable, Dict, Optional

VERSION = '1.2'
VERSIONS = ('1.2', '1.1', '1.0')     # offered in session.hello; 1.1: A5 signals (ADR 0004), 1.2: UI tree (ADR 0005)
CALL_TIMEOUT = 30.0
_k32 = ctypes.WinDLL('kernel32', use_last_error=True) if hasattr(ctypes, 'WinDLL') else None
if _k32 is not None:
    _k32.CreateFileW.restype = wintypes.HANDLE
_INVALID = wintypes.HANDLE(-1).value

EventListener = Callable[[str, Dict[str, Any]], None]


class LvmpError(Exception):
    """An LVMP error response; ``kind`` is the stable name (``not_supported``, ``vm_state``, ...)."""

    def __init__(self, kind: str, message: str):
        super().__init__(message)
        self.kind = kind


class LvmpClient:
    def __init__(self, pipe_name: str, on_event: Optional[EventListener] = None):
        self._pipe_name = pipe_name
        self._on_event = on_event
        self._handle = None
        self._ids = itertools.count(1)
        self._pending: Dict[int, Dict[str, Any]] = {}
        self._cond = threading.Condition()
        self._outgoing: list = []
        self.closed = threading.Event()

    def connect(self, timeout: float = 60.0, events=('vm.state_changed', 'vm.boot_completed')) -> Dict[str, Any]:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            handle = _k32.CreateFileW(self._pipe_name, 0xC0000000, 0, None, 3, 0, None)
            if handle not in (None, _INVALID):
                self._handle = handle
                break
            time.sleep(0.2)
        if self._handle is None:
            raise LvmpError('timeout', f'LVMP endpoint {self._pipe_name} did not appear')
        threading.Thread(target=self._loop, name='lvmp-client', daemon=True).start()
        return self.call('session.hello', {'client': 'luzarix-engine', 'versions': list(VERSIONS), 'events': list(events)})

    def call(self, method: str, params: Optional[Dict[str, Any]] = None, timeout: float = CALL_TIMEOUT) -> Any:
        if self.closed.is_set():
            raise LvmpError('guest_unavailable', 'LVMP connection closed')
        request_id = next(self._ids)
        message = {'jsonrpc': '2.0', 'id': request_id, 'request_id': uuid.uuid4().hex, 'method': method}
        if params is not None:
            message['params'] = params
        with self._cond:
            self._outgoing.append((json.dumps(message) + '\n').encode())
            deadline = time.monotonic() + timeout
            while request_id not in self._pending:
                remaining = deadline - time.monotonic()
                if remaining <= 0 or self.closed.is_set():
                    raise LvmpError('timeout', f'{method}: no answer')
                self._cond.wait(remaining)
            response = self._pending.pop(request_id)
        if 'error' in response:
            error = response['error']
            raise LvmpError(error.get('data', {}).get('kind', 'internal_error'), error.get('message', ''))
        return response.get('result')

    def close(self) -> None:
        self.closed.set()
        if self._handle:
            _k32.CloseHandle(self._handle)
            self._handle = None

    def _dispatch(self, line: bytes) -> None:
        try:
            message = json.loads(line)
        except ValueError:
            return
        if 'id' in message and message.get('id') is not None:
            with self._cond:
                self._pending[message['id']] = message
                self._cond.notify_all()
        elif 'method' in message and self._on_event:
            self._on_event(message['method'], message.get('params') or {})

    def _loop(self) -> None:
        buffer, count, done = b'', wintypes.DWORD(), wintypes.DWORD()
        chunk = ctypes.create_string_buffer(65536)
        while not self.closed.is_set():
            with self._cond:
                outgoing, self._outgoing = self._outgoing, []
            for data in outgoing:
                _k32.WriteFile(self._handle, data, len(data), ctypes.byref(done), None)
            if not _k32.PeekNamedPipe(self._handle, None, 0, None, ctypes.byref(count), None):
                break
            if count.value:
                _k32.ReadFile(self._handle, chunk, min(count.value, 65536), ctypes.byref(done), None)
                buffer += chunk.raw[:done.value]
                while b'\n' in buffer:
                    line, buffer = buffer.split(b'\n', 1)
                    self._dispatch(line)
            elif not outgoing:
                time.sleep(0.005)
        self.closed.set()
        with self._cond:
            self._cond.notify_all()
