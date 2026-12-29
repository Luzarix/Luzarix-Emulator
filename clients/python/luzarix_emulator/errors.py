# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The one exception of the client."""

from __future__ import annotations

from typing import Optional


class ApiError(Exception):
    """A failed call: ``kind`` from the service (``not_found``, ``force_required``, …), or one of this side:
    ``transport``, ``timeout`` and, over the network, ``unauthorized``, ``forbidden`` and ``untrusted``."""

    def __init__(self, kind: str, message: str, detail: Optional[str] = None):
        super().__init__(f"{message} ({kind})")
        self.kind, self.message, self.detail = kind, message, detail
