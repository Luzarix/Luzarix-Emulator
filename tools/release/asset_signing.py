# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Signatures of the released documents (ADR 0028): minisign (Ed25519 over BLAKE2b-512), as `luz-fetch` checks them.

Signing is a step of its own with exchangeable signers: the release key from the environment or from a file outside the
repository (the Secrets vault writes it after the owner's approval), an external program, or a key made for a rehearsal.
No secret is ever printed. Whatever signs, the result is checked against the keys the service trusts.
"""

from __future__ import annotations

import base64
import binascii
import hashlib
import os
import re
import shlex
import subprocess
import time
from pathlib import Path
from typing import Protocol

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey

REPO = Path(__file__).resolve().parents[2]
TRUSTED = REPO / "vmm" / "crates" / "service" / "luz-fetch" / "src" / "sign.rs"
# The release key: base64 of the 32-byte Ed25519 seed or of the PKCS#8 document, or a PEM text.
KEY_VARIABLE = "LUZARIX_RELEASE_SIGNING_KEY"
SUFFIX = ".minisig"


class Signer(Protocol):
    def sign(self, document: Path) -> None:
        """Writes `<document>.minisig`."""


def signature_path(document: Path) -> Path:
    return document.with_name(document.name + SUFFIX)


def raw(key: Ed25519PublicKey) -> bytes:
    return key.public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)


def key_id(public: bytes) -> bytes:
    """The key's id in signatures, derived from the public key, so the seed alone is the whole key."""
    return hashlib.blake2b(public, digest_size=8).digest()


def public_line(key: Ed25519PublicKey) -> str:
    """The key as minisign writes it and `PROJECT_KEYS` / `download.trusted_keys` hold it."""
    public = raw(key)
    return base64.b64encode(b"Ed" + key_id(public) + public).decode()


def public_key(text: str) -> Ed25519PublicKey:
    """A public key as the Secrets vault gives it: PEM, or base64 of the 32 bytes or of the DER document."""
    value = text.strip()
    try:
        if value.startswith("-----BEGIN"):
            key = serialization.load_pem_public_key(value.replace("\\n", "\n").encode())
        else:
            data = base64.b64decode(value, validate=True)
            key = Ed25519PublicKey.from_public_bytes(data) if len(data) == 32 else serialization.load_der_public_key(data)
    except (ValueError, TypeError, binascii.Error):
        key = None
    if not isinstance(key, Ed25519PublicKey):
        raise SystemExit("not an Ed25519 public key") from None
    return key


class KeySigner:
    """Signs with a key in memory."""

    def __init__(self, key: Ed25519PrivateKey):
        self.key = key

    @property
    def public_line(self) -> str:
        return public_line(self.key.public_key())

    def sign(self, document: Path) -> None:
        signature = self.key.sign(hashlib.blake2b(document.read_bytes()).digest())
        comment = f"timestamp:{int(time.time())}\tfile:{document.name}\thashed"
        whole = self.key.sign(signature + comment.encode())
        line = b"ED" + key_id(raw(self.key.public_key())) + signature
        text = (f"untrusted comment: signature of a Luzarix Emulator release\n{base64.b64encode(line).decode()}\n"
                f"trusted comment: {comment}\n{base64.b64encode(whole).decode()}\n")
        signature_path(document).write_bytes(text.encode())


class CommandSigner:
    """Lets a program sign: `{file}` in the command is the document; it writes `<document>.minisig`."""

    def __init__(self, command: str):
        if "{file}" not in command:
            raise SystemExit("--sign-command needs {file}: the document to sign")
        self.words = shlex.split(command)

    def sign(self, document: Path) -> None:
        words = [word.replace("{file}", str(document)) for word in self.words]
        if subprocess.run(words, check=False).returncode or not signature_path(document).is_file():
            raise SystemExit(f"the signing program did not sign {document.name}")


def environment_signer() -> KeySigner:
    """The signer of the release key in `LUZARIX_RELEASE_SIGNING_KEY`."""
    value = os.environ.get(KEY_VARIABLE, "").strip()
    if not value:
        raise SystemExit(f"no signing key: {KEY_VARIABLE} is not set and no --key-file is named (docs/releasing.md); "
                         "a test run: --rehearsal")
    return key_signer(value, KEY_VARIABLE)


def file_signer(path: Path) -> KeySigner:
    """The signer of the release key in a file; one inside the repository could be committed and is refused."""
    if path.resolve().is_relative_to(REPO):
        raise SystemExit(f"{path.name}: a private key has no place in the repository")
    try:
        return key_signer(path.read_text(encoding="utf-8").strip(), path.name)
    except (OSError, UnicodeDecodeError) as error:
        raise SystemExit(f"{path.name}: {type(error).__name__}, no signing key") from None


def key_signer(value: str, origin: str) -> KeySigner:
    """The signer of a key in one of its written forms; `origin` names it in a refusal."""
    try:
        if value.startswith("-----BEGIN"):
            key = serialization.load_pem_private_key(value.replace("\\n", "\n").encode(), None)
        else:
            data = base64.b64decode(value, validate=True)
            key = (Ed25519PrivateKey.from_private_bytes(data) if len(data) == 32
                   else serialization.load_der_private_key(data, None))
    except (ValueError, TypeError, binascii.Error):
        key = None
    if not isinstance(key, Ed25519PrivateKey):
        raise SystemExit(f"{origin} is not an Ed25519 private key") from None
    return KeySigner(key)


def rehearsal_signer() -> KeySigner:
    """A key made now and forgotten at the end: the service trusts it only where a test names it."""
    return KeySigner(Ed25519PrivateKey.generate())


def project_keys(source: Path = TRUSTED) -> list[str]:
    """The public keys compiled into the service (`PROJECT_KEYS`)."""
    found = re.search(r"PROJECT_KEYS: &\[&str\] = &\[(.*?)\];", source.read_text(encoding="utf-8"), re.DOTALL)
    if not found:
        raise SystemExit(f"{source.name}: no PROJECT_KEYS")
    return re.findall(r'"([^"]+)"', found.group(1))


def release_keys(source: Path = TRUSTED) -> list[str]:
    """[`project_keys`], or the reason why no release can be made yet."""
    keys = project_keys(source)
    if not keys:
        raise SystemExit("the service trusts no release key yet (PROJECT_KEYS in luz-fetch/src/sign.rs): "
                         "nothing it would accept can be made; a test run: --rehearsal")
    return keys


def verified(document: bytes, signature: str, keys: list[str]) -> bool:
    """Whether one of `keys` (public lines) made `signature` (the text of a `.minisig`) for `document`."""
    try:
        _, line, comment, whole = signature.replace("\r\n", "\n").rstrip("\n").split("\n")
        made, proof = base64.b64decode(line, validate=True), base64.b64decode(whole, validate=True)
    except ValueError:
        return False
    algorithm, name, body = made[:2], made[2:10], made[10:]
    message = {b"ED": lambda: hashlib.blake2b(document).digest(), b"Ed": lambda: document}.get(algorithm)
    if message is None or not comment.startswith("trusted comment: "):
        return False
    for text in keys:
        public = base64.b64decode(text)
        if public[2:10] != name:
            continue
        key = Ed25519PublicKey.from_public_bytes(public[10:])
        try:
            key.verify(body, message())
            key.verify(proof, body + comment.removeprefix("trusted comment: ").encode())
            return True
        except InvalidSignature:
            continue
    return False
