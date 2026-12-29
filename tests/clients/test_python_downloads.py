# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The download calls of the Python client against a scripted service (an in-memory pipe, no ``luzd``)."""

import json
import os
import sys
import threading
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "clients" / "python"))
pytestmark = pytest.mark.skipif(os.name != "nt", reason="the client is Windows only for now")
if os.name == "nt":
    from luzarix_emulator import ApiError, Client


class ScriptedPipe:
    """Answers each request with what ``script(request)`` returns: a list of messages."""

    def __init__(self, script):
        self.script, self.requests, self._data = script, [], b""
        self._lock = threading.Lock()

    def write(self, data):
        request = json.loads(data)
        self.requests.append(request)
        with self._lock:
            for message in self.script(request):
                self._data += (json.dumps(message) + "\n").encode()
        return True

    def available(self):
        return len(self._data)

    def read(self, limit=65536):
        with self._lock:
            out, self._data = self._data[:limit], self._data[limit:]
        return out

    def close(self):
        pass


def progress(item, kind, percent):
    return {"jsonrpc": "2.0", "method": "pull.progress", "params": {
        "item": item, "kind": kind, "stage": "download", "percent": percent, "bytes": percent, "total": 100}}


def answer(request, result=None, error=None):
    body = {"error": error} if error else {"result": result if result is not None else {}}
    return {"jsonrpc": "2.0", "id": request["id"], **body}


def script(request):
    method = request["method"]
    if method == "runtime.pull":
        return [progress("android-x@1", "image", 1), progress("runtime-windows-x86_64@0.1.0", "runtime", 50),
                answer(request, {"version": "0.1.0"})]
    if method == "images.pull":
        return [progress("android-17-x86_64-luz@2", "image", 40), progress("android-17-x86_64-luzz@2", "image", 1),
                answer(request, error={"code": -32012, "message": "the download was cancelled",
                                       "data": {"kind": "cancelled", "retryable": False}})]
    return [answer(request, {"items": []})]


@pytest.fixture()
def client():
    instance = Client(ScriptedPipe(script))
    yield instance
    instance.close()


def test_runtime_pull_reports_its_own_progress(client):
    seen = []
    assert client.runtime_pull(on_progress=seen.append) == {"version": "0.1.0"}
    assert [event["percent"] for event in seen] == [50]
    assert client._pipe.requests[-1]["params"] == {} and not client._listeners


def test_image_pull_filters_by_image_and_raises_the_service_error(client):
    seen = []
    with pytest.raises(ApiError) as cancelled:
        client.image_pull("android-17-x86_64-luz", on_progress=seen.append)
    assert cancelled.value.kind == "cancelled" and cancelled.value.message == "the download was cancelled"
    assert [event["percent"] for event in seen] == [40] and not client._listeners


def test_catalog_runtimes_and_cancel(client):
    client.catalog_list(refresh=True)
    client.runtime_list()
    client.pull_cancel("runtime-windows-x86_64@0.1.0")
    sent = [(r["method"], r.get("params")) for r in client._pipe.requests]
    assert sent == [("catalog.list", {"refresh": True}), ("runtime.list", None),
                    ("pull.cancel", {"item": "runtime-windows-x86_64@0.1.0"})]


def test_a_failing_progress_handler_does_not_end_the_connection(client):
    def broken(event):
        raise RuntimeError("handler")

    client.runtime_pull(on_progress=broken)
    assert client.catalog_list() == {"items": []}
