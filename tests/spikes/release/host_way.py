# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The internet for a Windows Sandbox that has no network of its own: its connections are made by this computer.

A VPN with a kill switch leaves the sandbox without the internet, and a hole in the kill switch is no way out. So the
sandbox gets no network at all: `Entrance`, an HTTP proxy on its loopback, passes every connection through a shared
folder to `Carrier`, an ordinary program of this computer, whose connections go the way all the others go.

Each connection has two files that only grow, `<n>.up` and `<n>.down`, made by the sandbox. It keeps them open: a file
it would have to look for appears there up to ten seconds late.
"""

from __future__ import annotations

import ipaddress
import os
import socket
import ssl
import subprocess
import threading
import time
from collections import Counter
from pathlib import Path
from urllib.parse import urlsplit

BLOCK = 256 * 1024
HEAD_LIMIT = 64 * 1024
PORTS = (80, 443)
STAYS_INSIDE = "<local>;127.0.0.1;localhost;*.localhost"


class Refused(Exception):
    pass


class Written:
    """The writing end of a file: blocks with their length before them, an empty one is the end."""

    def __init__(self, path: Path, mode: str):
        self.file = path.open(mode, buffering=0)

    def send(self, data: bytes) -> None:
        self.file.write(len(data).to_bytes(4, "big") + data)


class Read:
    """The reading end, which waits for what is not written yet."""

    def __init__(self, path: Path, mode: str, closed: threading.Event):
        self.file, self.closed = path.open(mode, buffering=0), closed

    def exactly(self, count: int) -> bytes:
        found, pause = b"", 0.001
        while len(found) < count:
            if part := self.file.read(count - len(found)):
                found, pause = found + part, 0.001
            elif self.closed.is_set():
                raise ConnectionAbortedError
            else:
                time.sleep(pause)
                pause = min(pause * 1.5, 0.02)
        return found

    def receive(self) -> bytes:
        return self.exactly(int.from_bytes(self.exactly(4), "big"))


def joined(line: socket.socket, incoming: Read, outgoing: Written) -> int:
    """Passes bytes between a socket and the files until both directions have ended; the bytes that came in by file."""
    def out() -> None:
        try:
            while data := line.recv(BLOCK):
                outgoing.send(data)
        except OSError:
            pass
        outgoing.send(b"")

    sender, passed = threading.Thread(target=out, daemon=True), 0
    sender.start()
    try:
        while data := incoming.receive():
            line.sendall(data)
            passed += len(data)
        line.shutdown(socket.SHUT_WR)
    except OSError:
        end(line)
    sender.join()
    line.close()
    return passed


def end(line: socket.socket) -> None:
    try:
        line.shutdown(socket.SHUT_RDWR)
    except OSError:
        pass


class Entrance:
    """In the sandbox: the proxy that Windows and the programs there are told to use."""

    def __init__(self, folder: Path):
        self.folder, self.closed, self.count = folder, threading.Event(), 0
        self.listener = socket.create_server(("127.0.0.1", 0))
        self.address = f"127.0.0.1:{self.listener.getsockname()[1]}"
        threading.Thread(target=self._listen, daemon=True).start()

    def _listen(self) -> None:
        while True:
            try:
                line, _ = self.listener.accept()
            except OSError:
                return
            self.count += 1
            threading.Thread(target=self._pass_on, args=(line, self.count), daemon=True).start()

    def _pass_on(self, line: socket.socket, number: int) -> None:
        down = Read(self.folder / f"{number}.down", "w+b", self.closed)
        up = Written(self.folder / f"{number}.up", "wb")  # the second file: the carrier looks for this one
        with down.file, up.file:
            joined(line, down, up)

    def use(self) -> None:
        """Tells Windows, for this user and for its services, and the programs started from here."""
        import winreg

        settings = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings"
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, settings) as key:
            winreg.SetValueEx(key, "ProxyServer", 0, winreg.REG_SZ, self.address)
            winreg.SetValueEx(key, "ProxyOverride", 0, winreg.REG_SZ, STAYS_INSIDE)
            winreg.SetValueEx(key, "ProxyEnable", 0, winreg.REG_DWORD, 1)
        subprocess.run(["netsh", "winhttp", "set", "proxy", self.address, STAYS_INSIDE], check=True, capture_output=True)
        os.environ.update(HTTPS_PROXY=f"http://{self.address}", NO_PROXY="127.0.0.1,localhost")

    def reaches(self, host: str, limit: float = 20) -> bool:
        try:
            with socket.create_connection(self.listener.getsockname(), 5) as line:
                line.settimeout(limit)
                line.sendall(f"CONNECT {host}:443 HTTP/1.1\r\n\r\n".encode("ascii"))
                return line.recv(BLOCK).startswith(b"HTTP/1.1 200")
        except OSError:
            return False

    def close(self) -> None:
        self.closed.set()
        self.listener.close()


class Carrier:
    """On this computer: makes the connections. `source`: only from this address, so never past a VPN that has it."""

    def __init__(self, folder: Path, source: str = "", reach=None):
        self.folder, self.source, self.reach = folder, source, reach or self._public
        self.closed, self.carried, self.refused = threading.Event(), Counter(), Counter()
        folder.mkdir(parents=True, exist_ok=True)
        threading.Thread(target=self._watch, daemon=True).start()

    def _watch(self) -> None:
        known: set[str] = set()
        while not self.closed.wait(0.01):
            for up in self.folder.glob("*.up"):
                if up.name not in known:
                    known.add(up.name)
                    threading.Thread(target=self._carry, args=(up,), daemon=True).start()

    def _public(self, host: str, port: int) -> socket.socket:
        """The web and nothing else: not this computer, not its network."""
        address = socket.getaddrinfo(host, port, socket.AF_INET, socket.SOCK_STREAM)[0][4][0]
        if port not in PORTS or not ipaddress.ip_address(address).is_global:
            raise Refused(f"{host}:{port}")
        return socket.create_connection((address, port), 20, source_address=(self.source, 0) if self.source else None)

    def _carry(self, path: Path) -> None:
        up, down = Read(path, "rb", self.closed), Written(path.with_suffix(".down"), "r+b")
        with up.file, down.file:
            try:
                head = up.receive()
                while b"\r\n\r\n" not in head and len(head) < HEAD_LIMIT and (more := up.receive()):
                    head += more
                host, port, first, secure = asked(head)
            except (ConnectionAbortedError, ValueError, IndexError):
                return down.send(b"")
            try:
                line = self.reach(host, port)
                if secure:
                    line = ssl.create_default_context().wrap_socket(line, server_hostname=host)
            except (OSError, Refused):
                self.refused[host] += 1
                down.send(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                return down.send(b"")
            line.settimeout(None)
            if first:
                line.sendall(first)
            else:
                down.send(b"HTTP/1.1 200 Connection established\r\n\r\n")
            self.carried[host] += 1
            joined(line, up, down)

    def close(self) -> None:
        self.closed.set()


def asked(head: bytes) -> tuple[str, int, bytes, bool]:
    """Where a proxy request goes, what to send there first (nothing for CONNECT), and whether the encryption is left to
    the proxy: the downloader of an NSIS setup asks for `https://` addresses that way."""
    lines, rest = head.split(b"\r\n\r\n", 1)
    first, *fields = lines.split(b"\r\n")
    method, target, version = first.split(b" ")
    if method == b"CONNECT":
        host, port = target.decode("ascii").rsplit(":", 1)
        return host, int(port), b"", False
    url = urlsplit(target.decode("ascii"))
    secure = url.scheme == "https"
    if url.scheme not in ("http", "https") or not url.hostname:
        raise ValueError(target)
    path = (url.path or "/") + (f"?{url.query}" if url.query else "")
    kept = [field for field in fields if not field.lower().startswith((b"connection:", b"proxy-"))]
    # One request for each connection: the next one may be for another server.
    start = [b" ".join((method, path.encode("ascii"), version)), *kept, b"Connection: close"]
    return url.hostname, url.port or (443 if secure else 80), b"\r\n".join(start) + b"\r\n\r\n" + rest, secure
