# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The Python client of lea/1 against a real ``luzd`` (WU-API-06): started by the client itself in an empty data
folder on its own endpoint; devices created, changed and deleted without booting a VM.

Needs ``LUZD_EXE`` (a built ``luzd``); skipped without it.
"""

import json
import os
import sys
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "clients" / "python"))
from luzarix_emulator import ApiError, Client  # noqa: E402

LUZD = os.environ.get("LUZD_EXE")
pytestmark = pytest.mark.skipif(os.name != "nt" or not (LUZD and Path(LUZD).is_file()),
                                reason="needs Windows and LUZD_EXE")
IMAGE = "android-17-x86_64-luz"


@pytest.fixture()
def service(tmp_path, monkeypatch):
    images = tmp_path / "images" / IMAGE
    images.mkdir(parents=True)
    (images / "pack.json").write_text(json.dumps({
        "kind": "image", "version": "2026.12.6", "platform": {"arch": "x86_64"},
        "android": {"version": "17", "api_level": 37, "variant": "luz"}, "files": [{"size_bytes": 1}]}))
    config = tmp_path / "config"
    config.mkdir()
    (config / "settings.json").write_text(json.dumps({
        "images_dir": str(tmp_path / "images"), "runtime_dir": str(tmp_path), "crosvm": str(tmp_path / "x.exe"),
        "python": "python"}))
    monkeypatch.setenv("LUZD_DATA_DIR", str(tmp_path / "data"))
    monkeypatch.setenv("LUZD_CONFIG_DIR", str(config))
    monkeypatch.setenv("LUZD_ENDPOINT", rf"\\.\pipe\luzd-python-test-{os.getpid()}-{time.time_ns()}")
    client = Client.connect("python-test/1.0", events=["device.added", "device.updated", "device.removed"],
                            luzd=Path(LUZD))
    yield client
    try:
        client.call("service.shutdown", {"stop_devices": True})
    finally:
        client.close()


def config():
    return {"luz_config": "1.1", "profile": "testing", "image": {"id": IMAGE}}


def test_devices_through_the_service(service):
    assert service.hello["client"] == "python-test"
    created = service.call("devices.create", {"name": "Phone", "labels": {"owner": "py"}, "config": config()})
    assert created["creator"] == "python-test" and created["state"] == "stopped"
    event = service.next_event(5)
    assert event[0] == "device.added" and event[1]["id"] == created["id"]
    renamed = service.call("devices.update", {"device": "phone", "name": "Tablet"})
    assert renamed["name"] == "Tablet"
    assert [d["name"] for d in service.call("devices.list")["devices"]] == ["Tablet"]
    service.call("devices.delete", {"device": created["id"]})
    kinds = [service.next_event(5)[0] for _ in range(2)]
    assert kinds == ["device.updated", "device.removed"]


def test_errors_and_retries(service):
    with pytest.raises(ApiError) as missing:
        service.call("devices.get", {"device": "nobody"})
    assert missing.value.kind == "not_found"
    first = service.call("devices.create", {"name": "Once", "config": config()}, request_id="create-once")
    again = service.call("devices.create", {"name": "Once", "config": config()}, request_id="create-once")
    assert first["id"] == again["id"]
    with pytest.raises(ApiError) as taken:
        service.call("devices.create", {"name": "ONCE", "config": config()})
    assert taken.value.kind == "conflict" and taken.value.detail == "name"
