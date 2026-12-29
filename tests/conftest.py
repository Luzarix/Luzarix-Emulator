# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Shared pytest setup: make `ci/` importable for the tests of the check scripts."""

import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "ci"))
sys.path.insert(0, str(REPO / "tests" / "contracts"))
