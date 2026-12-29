# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The WebSocket of the API over the network, the token in ``Authorization``.

The frames are those of the package ``websockets`` (its protocol without I/O, imported on use); the socket is read
and written here, by the one thread of the client that does it for the pipe too: a TLS socket must not be shared.
No message here names the token.
"""

from __future__ import annotations

import re
import socket
import ssl
import time
from pathlib import Path
from typing import Any, Optional, Union

from luzarix_emulator import network
from luzarix_emulator.errors import ApiError

MESSAGE_LIMIT = 4 * 1024 * 1024
_SEND_TIMEOUT = 20.0
# The service sends a ping every 30 s: this long without anything and it is gone.
_SILENCE = 90.0


def _status_error(status: int) -> ApiError:
    if status == 401:
        return ApiError("unauthorized", "the service did not accept the token (401); add a new one in the Manager "
                                        "(Settings, Access from other computers) or with `luzctl access add`")
    if status == 403:
        return ApiError("forbidden", "the service refused this host name (403); add the computer's name to "
                                     "network.hosts, or connect by its IP address")
    if status == 404:
        return ApiError("transport", "there is no lea/1 at this address (404); check address and port")
    return ApiError("transport", f"the service refused the connection (status {status})")


def _close_error(code: Optional[int]) -> ApiError:
    why = {1008: "the service waited too long for session.hello (1008)", 1009: "a message was longer than 4 MiB (1009)",
           1002: "the service saw a protocol error (1002); update the older of client and service"}.get(
               code or 0, "the connection was lost, its token was removed or network access was switched off; "
                          "connect again")
    return ApiError("transport", f"the connection ended: {why}")


class Link:
    """A connected WebSocket behind the face of ``pipe.Pipe``: the client reads and writes lines. One thread."""

    def __init__(self, sock: socket.socket, protocol: Any, events: "list[Any]"):
        self._sock, self._protocol = sock, protocol
        self._events = events
        self._parts: "list[bytes]" = []
        self._buffer = b""
        self._heard = time.monotonic()
        self._ended = False
        self.reason: Optional[ApiError] = None
        sock.settimeout(0)

    def available(self) -> int:
        """Bytes of whole messages waiting; -1 when the connection is gone."""
        if not self._buffer:
            self._receive()
            self._take()
        if self._buffer:
            return len(self._buffer)
        if self._ended or time.monotonic() - self._heard > _SILENCE:
            close = self._protocol.close_rcvd
            self.reason = _close_error(close.code if close else None)
            return -1
        return 0

    def read(self, limit: int = 65536) -> bytes:
        data, self._buffer = self._buffer[:limit], self._buffer[limit:]
        return data

    def write(self, data: bytes) -> bool:
        try:
            self._protocol.send_text(data.rstrip(b"\n"))
            self._flush()
        except Exception:  # closed by the protocol or the socket: all end the connection
            self.reason = _close_error(None)
            return False
        return True

    def close(self) -> None:
        try:
            self._protocol.send_close(1000)
            self._flush()
        except Exception:  # already closed
            pass
        self._sock.close()

    def _receive(self) -> None:
        if self._ended:
            return
        try:
            data = self._sock.recv(65536)
        except (BlockingIOError, ssl.SSLWantReadError):
            return
        except OSError:
            data = b""
        self._heard = time.monotonic()
        if data:
            self._protocol.receive_data(data)
        else:
            self._ended = True
            self._protocol.receive_eof()
        self._events += self._protocol.events_received()
        try:
            self._flush()  # pongs and the answer to a close
        except OSError:
            self._ended = True

    def _take(self) -> None:
        """Joins the frames of the next messages into lines."""
        from websockets.frames import Opcode

        while self._events:
            frame = self._events.pop(0)
            if frame.opcode == Opcode.CLOSE:
                self._ended = True
            if frame.opcode not in (Opcode.TEXT, Opcode.CONT):
                continue
            self._parts.append(frame.data)
            if frame.fin:
                # A newline in JSON is only space between tokens; here it ends a message.
                self._buffer += b"".join(self._parts).replace(b"\n", b" ") + b"\n"
                self._parts = []

    def _flush(self) -> None:
        self._sock.settimeout(_SEND_TIMEOUT)
        try:
            for data in self._protocol.data_to_send():
                if data:
                    self._sock.sendall(data)
        finally:
            self._sock.settimeout(0)


def _handshake(sock: socket.socket, protocol: Any, token: str) -> "list[Any]":
    """Sends the request and reads the answer; returns the frames that came right after it."""
    request = protocol.connect()
    request.headers["Authorization"] = f"Bearer {token}"
    protocol.send_request(request)
    for data in protocol.data_to_send():
        sock.sendall(data)
    events: "list[Any]" = []
    while not events:
        data = sock.recv(65536)
        if not data:
            raise ApiError("transport", "the service closed the connection; it also does so above its limit of "
                                        "connections")
        protocol.receive_data(data)
        events = protocol.events_received()
    response, frames = events[0], events[1:]
    if response.status_code != 101:
        raise _status_error(response.status_code)
    if protocol.handshake_exc is not None:
        raise ApiError("transport", f"this is not the service: {protocol.handshake_exc}")
    return frames


def connect(address: str, token: str, certificate_file: Optional[Union[str, Path]] = None,
            certificate_sha256: Optional[str] = None, timeout: float = 10.0) -> Link:
    """Connects and authenticates; the session is opened by the caller."""
    try:
        from websockets.client import ClientProtocol
        from websockets.uri import parse_uri
    except ImportError:
        raise ApiError("transport", "the network needs the package websockets: python -m pip install "
                                    "\"websockets>=13\"") from None
    target = network.parse_address(address)
    if not re.fullmatch("[A-Za-z0-9._-]{1,200}", token):
        raise ApiError("invalid_request", "the token is not one: it looks like luz_ followed by 64 hex digits")
    if certificate_file is not None and certificate_sha256 is not None:
        raise ApiError("invalid_request", "give certificate_file or certificate_sha256, not both")
    if not target.tls and (certificate_file or certificate_sha256):
        raise ApiError("invalid_request", "a certificate needs wss://")
    sock = None
    try:
        sock = socket.create_connection((target.host, target.port), timeout)
        if target.tls:
            sock = network.secure(sock, target, certificate_file, certificate_sha256)
        scheme = "wss" if target.tls else "ws"
        protocol = ClientProtocol(parse_uri(f"{scheme}://{target.netloc}/lea/1"), max_size=MESSAGE_LIMIT)
        return Link(sock, protocol, _handshake(sock, protocol, token))
    except ApiError:
        if sock is not None:
            sock.close()
        raise
    except OSError as error:
        if sock is not None:
            sock.close()
        raise ApiError("transport", f"cannot connect: {error}. Check that network access is on and the firewall "
                                    "allows the port") from None
