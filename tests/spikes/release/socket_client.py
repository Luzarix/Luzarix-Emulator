# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A WebSocket client that may break every rule, for `rights_check.py`, and params made from a contract's schema."""

from __future__ import annotations

import base64
import json
import os
import re
import socket
import ssl
import struct

WAIT = 15
TEXT, CLOSE, PING = 1, 8, 9


def connect(port: int) -> socket.socket:
    return socket.create_connection(("127.0.0.1", port), WAIT)


def ended(raw: socket.socket) -> bool:
    """Whether the service closed the connection."""
    raw.settimeout(0.05)
    try:
        return raw.recv(1) == b""
    except TimeoutError:
        return False
    except OSError:
        return True


class Socket:
    """One connection: the request with whatever is asked for, then frames. The certificate is not looked at."""

    def __init__(self, port: int, token: str | None, path: str = "/lea/1", host: str = "127.0.0.1",
                 headers: dict | None = None, tls: bool = True):
        self.raw = connect(port)
        if tls:
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            context.check_hostname, context.verify_mode = False, ssl.CERT_NONE
            self.raw = context.wrap_socket(self.raw)
        lines = {"Host": f"{host}:{port}", "Upgrade": "websocket", "Connection": "Upgrade", "Sec-WebSocket-Version": "13",
                 "Sec-WebSocket-Key": base64.b64encode(os.urandom(16)).decode()}
        if token:
            lines["Authorization"] = f"Bearer {token}"
        lines.update(headers or {})
        text = f"GET {path} HTTP/1.1\r\n" + "".join(f"{name}: {value}\r\n" for name, value in lines.items()) + "\r\n"
        self.raw.sendall(text.encode())
        self.buffer = b""
        while b"\r\n\r\n" not in self.buffer and self._more():
            pass
        head, _, self.buffer = self.buffer.partition(b"\r\n\r\n")
        self.answer = head.decode("latin-1")
        found = re.match(r"HTTP/1\.1 (\d+)", self.answer)
        self.status = int(found.group(1)) if found else 0

    def __enter__(self) -> "Socket":
        return self

    def __exit__(self, *_: object) -> None:
        self.close()

    def close(self) -> None:
        self.raw.close()

    def _more(self) -> bool:
        try:
            data = self.raw.recv(65536)
        except OSError:
            return False
        self.buffer += data
        return bool(data)

    def _take(self, count: int) -> bytes:
        while len(self.buffer) < count:
            if not self._more():
                raise ConnectionError("the service closed the connection")
        data, self.buffer = self.buffer[:count], self.buffer[count:]
        return data

    def send(self, data: str | bytes, kind: int = TEXT, masked: bool = True, length: int | None = None) -> None:
        """One frame; `length` is what its header says."""
        data = data.encode() if isinstance(data, str) else data
        size, mask = len(data) if length is None else length, 0x80 if masked else 0
        head = bytes([0x80 | kind])
        if size < 126:
            head += bytes([mask | size])
        elif size < 1 << 16:
            head += bytes([mask | 126]) + struct.pack(">H", size)
        else:
            head += bytes([mask | 127]) + struct.pack(">Q", size)
        try:
            self.raw.sendall(head + (b"\0\0\0\0" if masked else b"") + data)     # a mask of zeros changes nothing
        except OSError:
            pass                                             # ended meanwhile: what it said is still to be read

    def frame(self) -> tuple[int, bytes]:
        first, size = self._take(2)
        if size & 0x7F == 126:
            size = struct.unpack(">H", self._take(2))[0]
        elif size & 0x7F == 127:
            size = struct.unpack(">Q", self._take(8))[0]
        return first & 15, self._take(size)

    def outcome(self) -> str:
        """`result`, the kind of an error, or `closed` with the code."""
        try:
            kind, data = self.frame()
            while kind == PING:
                kind, data = self.frame()
        except OSError:
            return "closed"
        if kind == CLOSE:
            return f"closed {struct.unpack('>H', data[:2])[0]}" if len(data) > 1 else "closed"
        message = json.loads(data)
        return message["error"]["data"]["kind"] if "error" in message else "result"

    def hello(self) -> None:
        if self.status != 101:
            raise ConnectionError(f"status {self.status}")
        params = {"client": "socket-check/1", "versions": ["1.9"], "events": []}
        self.send(json.dumps({"jsonrpc": "2.0", "id": 0, "method": "session.hello", "params": params}))
        if self.outcome() != "result":
            raise ConnectionError("session.hello was refused")


STRINGS = ("nobody", "KEY_HOME", "12345", "RU", "1.4", "+79991234567", "http://127.0.0.1:9/none", "socks5://127.0.0.1:9", "org.example.none", "en-US",
           "Europe/Berlin", "0" * 64, "androidboot.check")


def _text(schema: dict) -> str:
    pattern, least = schema.get("pattern"), schema.get("minLength", 0)
    for text in STRINGS:
        if len(text) >= least and (pattern is None or re.search(pattern, text)):
            return text
    raise ValueError(f"no text for {schema}")


def sample(contract: dict, schema: dict | None, everything: bool = False) -> object:
    """A value that fits `schema`; with `everything` its optional members too, where one can be made."""
    if not isinstance(schema, dict):
        return None
    if "$ref" in schema:
        return sample(contract, contract["$defs"][schema["$ref"].rsplit("/", 1)[1]], everything)
    if "const" in schema:
        return schema["const"]
    if "enum" in schema:
        return schema["enum"][0]
    for choice in ("oneOf", "anyOf"):
        if choice in schema:
            of = [one for one in schema[choice] if one.get("type") != "null"]
            value = sample(contract, of[0], everything)
            rest = {name: part for name, part in schema.items() if name != choice}
            return {**value, **sample(contract, rest, everything)} if isinstance(value, dict) and "properties" in rest else value
    kinds = schema.get("type", "object" if "properties" in schema else "null")
    kind = next(k for k in ([kinds] if isinstance(kinds, str) else kinds) if k != "null" or kinds == "null")
    if kind == "object":
        members, needed = schema.get("properties", {}), schema.get("required", [])
        return {name: sample(contract, part, everything) for name, part in members.items() if everything or name in needed}
    if kind == "array":
        return [sample(contract, schema["items"], everything)] if schema.get("minItems", 0) or everything else []
    if kind in ("integer", "number"):
        return schema.get("minimum", 1)
    return {"string": lambda: _text(schema), "boolean": lambda: False, "null": lambda: None}[kind]()
