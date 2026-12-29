# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The board health HAL patch (rom/pipeline/luzrom/health.py) on Cuttlefish's binary of build 16968706.

The binary comes from the vendor APEX `com.google.cf.health` (`luzrom.health.extract` in WSL); the test
reads it from LUZ_CF_HEALTH_BIN or <dev root>/scratch/health-service.cuttlefish and is skipped
without it.
"""

import os
import struct
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))
sys.path.insert(0, str(REPO / "tools"))

from devroot import dev_path  # noqa: E402
from luzrom import health  # noqa: E402

BINARY = Path(os.environ.get("LUZ_CF_HEALTH_BIN") or dev_path("scratch", "health-service.cuttlefish"))


@pytest.fixture(scope="module")
def original():
    if not BINARY.is_file():
        pytest.skip(f"no Cuttlefish health HAL at {BINARY}")
    return BINARY.read_bytes()


def test_patch_takes_out_the_fixed_values(original):
    patched, changes = health.patch(original)
    assert changes["UpdateHealthInfo"] == "ret"
    assert set(changes) == set(health.RETURNS + health.TO_BASE)
    assert "getCurrentAverageMicroamps" not in changes            # folded with getDiskStats & co.
    assert len(patched) == len(original) and sum(a != b for a, b in zip(original, patched)) <= 6 * 5
    functions = health._functions(original)
    for method in health.TO_BASE:
        address, _ = health._find(functions, "HealthImpl", method)
        base, _ = health._find(functions, "Health", method)
        offset = health._file_offset(original, address)
        assert patched[offset] == health.JMP
        assert struct.unpack_from("<i", patched, offset + 1)[0] == base - (address + 5)


def test_patch_refuses_a_patched_or_foreign_binary(original):
    patched, _ = health.patch(original)
    with pytest.raises(ValueError, match="already patched"):
        health.patch(patched)
    with pytest.raises(ValueError):
        health.patch(b"\x7fELF\x02" + b"\0" * 200)
