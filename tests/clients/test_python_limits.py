# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""How long the Python client waits: by method, unless the caller says."""
import json
import re
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "clients" / "python"))

from luzarix_emulator import client as module  # noqa: E402


class _Waiter:
    def __init__(self, waited):
        self.waited = waited

    def wait(self, timeout):
        self.waited.append(timeout)
        return False


@pytest.mark.parametrize("method, given, expected", [
    ("devices.list", {}, 120.0),
    ("devices.create", {}, 1200.0),
    ("devices.create", {"timeout": 5.0}, 5.0),
])
def test_the_limit_of_a_call(monkeypatch, method, given, expected):
    waited = []
    client = module.Client.__new__(module.Client)
    client.closed = module.threading.Event()
    client._ids, client._tag, client._pending = iter([1]), "t", {}
    client._lock, client._outgoing = module.threading.Lock(), module.queue.Queue()
    monkeypatch.setattr(module.threading, "Event", lambda: _Waiter(waited))
    with pytest.raises(module.ApiError) as failure:
        client.call(method, {}, **given)
    assert waited == [expected] and failure.value.kind == "timeout"


def test_long_calls_are_methods_of_the_contract_and_the_same_in_both_clients():
    methods = json.loads((ROOT / "docs" / "api.schema.json").read_text(encoding="utf-8"))["x-lea-methods"]
    assert module.LONG_CALLS <= set(methods)
    source = (ROOT / "clients" / "typescript" / "src" / "connection.ts").read_text(encoding="utf-8")
    listed = re.search(r"const LONG: .*?new Set\(\[(.*?)\]\)", source, re.S)
    assert listed and set(re.findall(r'"([^"]+)"', listed[1])) == module.LONG_CALLS
