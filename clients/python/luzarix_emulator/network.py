# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The address and the TLS connection of the API over the network (``docs/api.md``, "Network access").

With a certificate or a fingerprint the certificate of the service is checked right after the TLS handshake,
before the token or any other byte of HTTP is sent. No message here names the token.
"""

from __future__ import annotations

import hashlib
import ipaddress
import re
import socket
import ssl
from pathlib import Path
from typing import NamedTuple, Optional, Union
from urllib.parse import urlsplit

from luzarix_emulator.errors import ApiError

# The name in the certificate the service makes for itself.
OWN_NAME = "luzarix-emulator"
_SHA256 = "Compare with the certificate SHA-256 that the Manager or `luzctl access list` shows"


class Target(NamedTuple):
    netloc: str
    host: str
    port: int
    tls: bool


def _loopback(host: str) -> bool:
    if host == "localhost":
        return True
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False


def parse_address(address: str) -> Target:
    """``host:port`` (TLS), ``wss://…``, or ``ws://…`` for a loopback address."""
    full = "://" in address
    if not full and not re.search(r":\d+$", address):
        raise ApiError("invalid_request", "give the address as host:port, as the service shows it")
    try:
        url = urlsplit(address if full else f"wss://{address}")
        host, port = url.hostname, url.port
    except ValueError:
        raise ApiError("invalid_request", "the address cannot be read; give host:port or wss://host:port") from None
    if url.scheme not in ("ws", "wss") or not host:
        raise ApiError("invalid_request", "the address must start with wss:// or ws://")
    if "@" in url.netloc or "?" in address or "#" in address or url.path not in ("", "/", "/lea/1"):
        raise ApiError("invalid_request", "the address takes a host and a port only; the token goes into `token`")
    tls = url.scheme == "wss"
    if not tls and not _loopback(host):
        raise ApiError("invalid_request",
                       "ws:// sends the token unprotected and is for this computer only; use wss://")
    return Target(url.netloc, host, port or (443 if tls else 80), tls)


def secure(raw: socket.socket, target: Target, certificate_file: Optional[Union[str, Path]],
            certificate_sha256: Optional[str]) -> ssl.SSLSocket:
    """TLS over ``raw``, the certificate checked; nothing but the handshake has been sent when it returns."""
    pin, name = None, target.host
    if certificate_sha256 is not None:
        pin = certificate_sha256.replace(":", "").lower()
        if not re.fullmatch("[0-9a-f]{64}", pin):
            raise ApiError("invalid_request", "certificate_sha256 is 64 hex digits")
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
        # The pin takes the place of the authorities: it is compared below, before a byte of HTTP.
        context.check_hostname, context.verify_mode = False, ssl.CERT_NONE
    elif certificate_file is not None:
        try:
            pem = Path(certificate_file).read_text("ascii")
            pin = hashlib.sha256(ssl.PEM_cert_to_DER_cert(pem[:pem.index("-----END CERTIFICATE-----") + 25])).hexdigest()
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            context.load_verify_locations(cadata=pem)
        except (OSError, ValueError, ssl.SSLError) as error:
            raise ApiError("invalid_request", f"cannot read the certificate file: {error}") from None
        name = OWN_NAME
    else:
        context = ssl.create_default_context()
    context.minimum_version = ssl.TLSVersion.TLSv1_3
    try:
        secured = context.wrap_socket(raw, server_hostname=name)
    except ssl.SSLCertVerificationError as error:
        raise ApiError("untrusted", f"the certificate of the service is not trusted ({error.verify_message}); "
                                    f"nothing was sent. {_SHA256}") from None
    if pin is not None and hashlib.sha256(secured.getpeercert(True) or b"").hexdigest() != pin:
        secured.close()
        raise ApiError("untrusted", f"the service has another certificate than the one given; nothing was sent. "
                                    f"{_SHA256}")
    return secured
