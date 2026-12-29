# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Spike helper: host-side listeners for guest vsock connections of crosvm on Windows.

crosvm maps a guest connection to host port P onto the named pipe \\.\pipe\<guid>\vsock-P.
Each listener accepts connections and drains what the guest sends (stub host service).
Usage: python vsock_stub.py <guid> <port> [<port> ...]
"""
import ctypes
import sys
import threading
from ctypes import wintypes

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.CreateNamedPipeW.restype = wintypes.HANDLE
PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE, PIPE_WAIT, UNLIMITED = 3, 0, 0, 255
INVALID = wintypes.HANDLE(-1).value


def serve_one(name, port):
    while True:
        pipe = k32.CreateNamedPipeW(name, PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, UNLIMITED,
                                    65536, 65536, 0, None)
        if pipe in (None, INVALID):
            print(f"port {port}: CreateNamedPipe failed {ctypes.get_last_error()}", flush=True)
            return
        k32.ConnectNamedPipe(pipe, None)
        print(f"port {port}: guest connected", flush=True)
        threading.Thread(target=drain, args=(pipe, port), daemon=True).start()


def drain(pipe, port):
    buf = ctypes.create_string_buffer(65536)
    read = wintypes.DWORD()
    total = 0
    while k32.ReadFile(pipe, buf, 65536, ctypes.byref(read), None) and read.value:
        total += read.value
    print(f"port {port}: closed after {total} bytes", flush=True)
    k32.CloseHandle(pipe)


if __name__ == "__main__":
    guid = sys.argv[1]
    for port in map(int, sys.argv[2:]):
        threading.Thread(target=serve_one, args=(rf"\\.\pipe\{guid}\vsock-{port}", port), daemon=True).start()
    threading.Event().wait()
