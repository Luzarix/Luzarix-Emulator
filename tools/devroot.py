# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The developer's work folder outside the repository (ADR 0025): tools, downloads, build output, reports, scratch.

`LUZARIX_DEV_ROOT` in the environment, else `dev_root` in `host/runtime/local.json` (not tracked), else
`~/LuzarixDev`. Tools import it with the repository's `tools/` folder on `sys.path`:

    sys.path.insert(0, str(Path(__file__).resolve().parents[N] / "tools"))
    from devroot import dev_path
    AAPT2 = dev_path("tools", "aapt2", "aapt2.exe")
"""

from __future__ import annotations

import json
import os
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
LOCAL = REPO / "host" / "runtime" / "local.json"
VARIABLE = "LUZARIX_DEV_ROOT"


def dev_root() -> Path:
    value = os.environ.get(VARIABLE)
    if not value and LOCAL.is_file():
        value = json.loads(LOCAL.read_text(encoding="utf-8")).get("dev_root")
    return Path(value) if value else Path.home() / "LuzarixDev"


def dev_path(*parts: str) -> Path:
    """A path under the dev root."""
    return dev_root().joinpath(*parts)
