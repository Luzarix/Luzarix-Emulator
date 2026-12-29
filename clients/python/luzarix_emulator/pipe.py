# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Windows named pipes through ctypes for the client: open, peek, read, write, and the user's SID.

One synchronous handle must not be read and written from two threads at once (a blocked ReadFile holds back
WriteFile), so the client keeps all I/O of a connection on one thread and polls with ``available``.
"""

from __future__ import annotations

import ctypes
import time
from ctypes import wintypes
from typing import Optional

_k32 = ctypes.WinDLL("kernel32", use_last_error=True)
_advapi = ctypes.WinDLL("advapi32", use_last_error=True)
_HANDLE, _DWORD = wintypes.HANDLE, wintypes.DWORD
_k32.CreateFileW.restype = _HANDLE
_k32.CreateFileW.argtypes = [wintypes.LPCWSTR, _DWORD, _DWORD, ctypes.c_void_p, _DWORD, _DWORD, _HANDLE]
_k32.PeekNamedPipe.argtypes = [_HANDLE, ctypes.c_void_p, _DWORD, ctypes.c_void_p, ctypes.POINTER(_DWORD),
                               ctypes.c_void_p]
_k32.ReadFile.argtypes = [_HANDLE, ctypes.c_void_p, _DWORD, ctypes.POINTER(_DWORD), ctypes.c_void_p]
_k32.WriteFile.argtypes = [_HANDLE, ctypes.c_char_p, _DWORD, ctypes.POINTER(_DWORD), ctypes.c_void_p]
_k32.WaitNamedPipeW.argtypes = [wintypes.LPCWSTR, _DWORD]
_k32.CloseHandle.argtypes = [_HANDLE]
_k32.GetCurrentProcess.restype = _HANDLE
_k32.LocalFree.argtypes = [ctypes.c_void_p]
_advapi.OpenProcessToken.argtypes = [_HANDLE, _DWORD, ctypes.POINTER(_HANDLE)]
_advapi.GetTokenInformation.argtypes = [_HANDLE, ctypes.c_int, ctypes.c_void_p, _DWORD, ctypes.POINTER(_DWORD)]
_advapi.ConvertSidToStringSidW.argtypes = [ctypes.c_void_p, ctypes.POINTER(wintypes.LPWSTR)]

_INVALID = _HANDLE(-1).value
_GENERIC_READ_WRITE, _OPEN_EXISTING = 0xC0000000, 3
_ERROR_FILE_NOT_FOUND, _ERROR_PIPE_BUSY = 2, 231
_TOKEN_QUERY, _TOKEN_USER = 0x8, 1


class Pipe:
    """One connected client end."""

    def __init__(self, handle: int):
        self.handle = handle
        self._buffer = ctypes.create_string_buffer(65536)

    def available(self) -> int:
        """Bytes waiting to be read; -1 when the other end is gone."""
        count = _DWORD()
        if not _k32.PeekNamedPipe(self.handle, None, 0, None, ctypes.byref(count), None):
            return -1
        return count.value

    def read(self, limit: int = 65536) -> bytes:
        done = _DWORD()
        if not _k32.ReadFile(self.handle, self._buffer, min(limit, 65536), ctypes.byref(done), None):
            return b""
        return self._buffer.raw[:done.value]

    def write(self, data: bytes) -> bool:
        done = _DWORD()
        return bool(_k32.WriteFile(self.handle, data, len(data), ctypes.byref(done), None))

    def close(self) -> None:
        if self.handle:
            _k32.CloseHandle(self.handle)
            self.handle = 0


def connect(name: str, timeout: float) -> Optional[Pipe]:
    """Opens ``name``, retrying while it does not exist or is busy; None after ``timeout``."""
    deadline = time.monotonic() + timeout
    while True:
        handle = _k32.CreateFileW(name, _GENERIC_READ_WRITE, 0, None, _OPEN_EXISTING, 0, None)
        if handle not in (None, _INVALID):
            return Pipe(handle)
        error = ctypes.get_last_error()
        if time.monotonic() >= deadline or error not in (_ERROR_FILE_NOT_FOUND, _ERROR_PIPE_BUSY):
            return None
        if error == _ERROR_PIPE_BUSY:
            _k32.WaitNamedPipeW(name, 100)
        else:
            time.sleep(0.05)


def user_sid() -> str:
    """The current user's security identifier (``S-1-5-21-…``)."""
    token = _HANDLE()
    if not _advapi.OpenProcessToken(_k32.GetCurrentProcess(), _TOKEN_QUERY, ctypes.byref(token)):
        raise OSError(ctypes.get_last_error(), "OpenProcessToken")
    try:
        buffer = ctypes.create_string_buffer(512)
        needed = _DWORD()
        if not _advapi.GetTokenInformation(token, _TOKEN_USER, buffer, 512, ctypes.byref(needed)):
            raise OSError(ctypes.get_last_error(), "GetTokenInformation")
        sid = ctypes.c_void_p.from_buffer(buffer).value          # TOKEN_USER starts with the SID pointer
        text = wintypes.LPWSTR()
        if not _advapi.ConvertSidToStringSidW(sid, ctypes.byref(text)):
            raise OSError(ctypes.get_last_error(), "ConvertSidToStringSidW")
        value = text.value or ""
        _k32.LocalFree(ctypes.cast(text, ctypes.c_void_p))
        return value
    finally:
        _k32.CloseHandle(token)
