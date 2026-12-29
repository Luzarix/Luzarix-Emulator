# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The health HAL of the Luzarix board (stage A5): Cuttlefish's, without its fixed battery values.

Cuttlefish's `android.hardware.health-service.cuttlefish` (vendor APEX `com.google.cf.health`) is the
AOSP health implementation (`libhealth_aidl_impl`, reads `/sys/class/power_supply` like a phone)
with a subclass that overwrites everything with constants: 85 %, charging, 3.6 V, 25 °C and a fixed
battery serial. The board has a real battery device (crosvm goldfish battery, patch 0007, host
charge model), so the subclass is taken out of the binary:

- `HealthImpl::UpdateHealthInfo` returns at once (the values read from sysfs stay);
- `HealthImpl::getCapacity`, `getChargeStatus`, `getChargeCounterUah`, `getCurrentNowMicroamps`,
  `getBatteryHealthData` jump to the `Health` methods they override (same signature, `Health` is
  the primary base, so `this` is the same).

`HealthImpl::getCurrentAverageMicroamps` stays: its body ("unsupported") is identical to
`Health::getDiskStats`, `getStorageInfo`, `getHingeInfo` and `setChargingPolicy`, and the linker
folded them into one function (identical code folding) — patching it sent `getDiskStats` into the
current getter, which wrote over the `diskStats` vector of every update. Every patched function
must therefore carry one of Cuttlefish's own constants (85 %, 1900000 µAh, 400000 µA, its
battery date), which a folded shared body cannot.

Functions are found by name in the binary's MiniDebugInfo (`.gnu_debugdata`: an xz-compressed ELF
with the function symbols), never by fixed addresses; the patch refuses a binary it does not
recognise. The binary needs only LL-NDK libraries, so it runs from `/product`.
"""

from __future__ import annotations

import lzma
import re
import shutil
import struct
import subprocess
import zipfile
from dataclasses import dataclass
from pathlib import Path

APEX = "apex/com.google.cf.health.apex"
BINARY = "/bin/hw/android.hardware.health-service.cuttlefish"
RETURNS = ("UpdateHealthInfo",)
TO_BASE = ("getCapacity", "getChargeStatus", "getChargeCounterUah", "getCurrentNowMicroamps", "getBatteryHealthData")
# A constant of Cuttlefish's fixed values each patched function must contain (see the module doc).
SIGNATURES = {"UpdateHealthInfo": 1900000, "getCapacity": 85, "getChargeStatus": 2, "getChargeCounterUah": 1900000,
              "getCurrentNowMicroamps": 400000, "getBatteryHealthData": 1689787603}
RET, JMP = 0xC3, 0xE9


@dataclass
class _Section:
    name: str
    type: int
    addr: int
    offset: int
    size: int
    link: int
    entsize: int


def _sections(data: bytes) -> list[_Section]:
    if data[:4] != b"\x7fELF" or data[4] != 2:
        raise ValueError("not a 64-bit ELF")
    shoff, = struct.unpack_from("<Q", data, 0x28)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", data, 0x3A)
    if not shnum or shstrndx >= shnum or shoff + shnum * shentsize > len(data):
        raise ValueError("no section table")
    raw = [struct.unpack_from("<IIQQQQIIQQ", data, shoff + i * shentsize) for i in range(shnum)]
    names = raw[shstrndx][4]
    result = []
    for name, kind, _flags, addr, offset, size, link, _info, _align, entsize in raw:
        label = data[names + name:data.index(b"\0", names + name)].decode()
        result.append(_Section(label, kind, addr, offset, size, link, entsize))
    return result


def _functions(data: bytes) -> dict[str, tuple[int, int]]:
    """Mangled name -> (address, size) of the functions in the MiniDebugInfo."""
    sections = _sections(data)
    debug = next((s for s in sections if s.name == ".gnu_debugdata"), None)
    if debug is None:
        raise ValueError("no .gnu_debugdata (MiniDebugInfo) in the binary")
    inner = lzma.decompress(data[debug.offset:debug.offset + debug.size])
    inner_sections = _sections(inner)
    symtab = next(s for s in inner_sections if s.type == 2)          # SHT_SYMTAB
    strtab = inner_sections[symtab.link]
    result = {}
    for pos in range(symtab.offset, symtab.offset + symtab.size, symtab.entsize):
        name, info, _other, _shndx, value, size = struct.unpack_from("<IBBHQQ", inner, pos)
        if info & 0xF == 2 and value:                                 # STT_FUNC
            start = strtab.offset + name
            result[inner[start:inner.index(b"\0", start)].decode()] = (value, size)
    return result


def _file_offset(data: bytes, address: int) -> int:
    phoff, = struct.unpack_from("<Q", data, 0x20)
    phentsize, phnum = struct.unpack_from("<HH", data, 0x36)
    for i in range(phnum):
        kind, flags, offset, vaddr, _paddr, filesz, _memsz, _align = struct.unpack_from(
            "<IIQQQQQQ", data, phoff + i * phentsize)
        if kind == 1 and flags & 1 and vaddr <= address < vaddr + filesz:   # PT_LOAD, executable
            return offset + address - vaddr
    raise ValueError(f"0x{address:x} is not in an executable segment")


def _find(functions: dict[str, tuple[int, int]], cls: str, method: str) -> tuple[int, int]:
    pattern = re.compile(rf"^_ZN4aidl7android8hardware6health{len(cls)}{cls}{len(method)}{method}E")
    found = [value for name, value in functions.items() if pattern.match(name)]
    if len(found) != 1:
        raise ValueError(f"{cls}::{method}: {len(found)} matches in the symbols")
    return found[0]


def patch(data: bytes) -> tuple[bytes, dict[str, str]]:
    """The binary with the Cuttlefish subclass taken out, and what was changed."""
    functions = _functions(data)
    out = bytearray(data)
    changes = {}
    for method in RETURNS + TO_BASE:
        address, size = _find(functions, "HealthImpl", method)
        if size < 5:
            raise ValueError(f"HealthImpl::{method} is too small to patch ({size} bytes)")
        offset = _file_offset(data, address)
        if out[offset] in (RET, JMP):
            raise ValueError(f"HealthImpl::{method} is already patched")
        if struct.pack("<i", SIGNATURES[method]) not in data[offset:offset + size]:
            raise ValueError(f"HealthImpl::{method} does not hold Cuttlefish's value {SIGNATURES[method]} "
                             "(a different build, or code shared with other functions)")
        if method in RETURNS:
            out[offset] = RET
            changes[method] = "ret"
        else:
            base, _ = _find(functions, "Health", method)
            out[offset:offset + 5] = bytes([JMP]) + struct.pack("<i", base - (address + 5))
            changes[method] = f"jmp Health::{method}"
    return bytes(out), changes


def extract(vendor_image: Path, work: Path) -> Path:
    """Copies the Cuttlefish health HAL out of the vendor partition's APEX (WSL, root)."""
    point = work / "mnt-vendor-health"
    point.mkdir(parents=True, exist_ok=True)
    payload = work / "health_apex_payload.img"
    subprocess.run(["mount", "-t", "erofs", "-o", "loop,ro", str(vendor_image), str(point)], check=True)
    try:
        with zipfile.ZipFile(point / APEX) as apex, apex.open("apex_payload.img") as src, \
                payload.open("wb") as dst:
            shutil.copyfileobj(src, dst)
    finally:
        subprocess.run(["umount", str(point)], check=True)
    binary = work / "health-service.cuttlefish"
    subprocess.run(["debugfs", "-R", f"dump {BINARY} {binary}", str(payload)], check=True,
                   capture_output=True)
    payload.unlink()
    if not binary.is_file() or binary.stat().st_size == 0:
        raise RuntimeError(f"{BINARY} not found in the {APEX} payload")
    return binary
