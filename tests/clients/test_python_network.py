# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The Python client over the network: a scripted WebSocket service for refusals and lost connections, and a real
``luzd`` on loopback (own data folder and pipe, never the user's) for TLS and tokens.

Needs the package ``websockets``; the TLS tests also need ``LUZD_EXE`` (a built ``luzd``).
"""

import json
import os
import socket
import ssl
import sys
import threading
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "clients" / "python"))
from luzarix_emulator import ApiError, Client  # noqa: E402

pytest.importorskip("websockets")
from websockets.sync.server import serve  # noqa: E402

TOKEN = "luz_" + "ab" * 32
LUZD = os.environ.get("LUZD_EXE")
needs_luzd = pytest.mark.skipif(os.name != "nt" or not (LUZD and Path(LUZD).is_file()),
                                reason="needs Windows and LUZD_EXE")


def refused(kind, address, token=TOKEN, **certificate):
    with pytest.raises(ApiError) as failure:
        Client.connect_network("python-test/1.0", address, token, **certificate)
    assert failure.value.kind == kind, failure.value
    assert token not in str(failure.value)
    return failure.value


@pytest.fixture()
def scripted():
    """A plain WebSocket service on loopback: ``session.hello``, then what ``behave`` says."""
    seen, behave = [], {}

    def handle(peer):
        seen.append(peer.request.headers["Authorization"])
        for text in peer:
            request = json.loads(text)
            if request["method"] == "session.hello":
                peer.send(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": {"version": "1.9"}}))
            elif request["method"] == "devices.list":
                peer.send(json.dumps({"jsonrpc": "2.0", "method": "device.state", "params": {"state": "running"}}))
                peer.send(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": {"devices": []}}, indent=1))
            else:
                peer.close(behave.get("code", 1001))

    with serve(handle, "127.0.0.1", 0) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        yield f"ws://127.0.0.1:{server.socket.getsockname()[1]}", seen, behave
        server.shutdown()


@pytest.mark.parametrize("code,words", [(1001, "connect again"), (1009, "1009")])
def test_calls_events_and_a_lost_connection(scripted, code, words):
    address, seen, behave = scripted
    behave["code"] = code
    client = Client.connect_network("python-test/1.0", address, TOKEN, events=["device.state"])
    assert client.call("devices.list") == {"devices": []}
    assert client.next_event(5) == ("device.state", {"state": "running"})
    assert seen == [f"Bearer {TOKEN}"]
    for method in ("catalog.list", "devices.list"):
        with pytest.raises(ApiError) as failure:
            client.call(method, timeout=10)
        assert failure.value.kind == "transport" and words in failure.value.message, failure.value
    client.close()


def test_refuses_before_connecting():
    for address, token in [("ws://192.0.2.20:7440", TOKEN), (f"wss://192.0.2.20:7440/?t={TOKEN}", TOKEN),
                           (f"wss://u:{TOKEN}@192.0.2.20:7440", TOKEN), ("192.0.2.20", TOKEN),
                           ("127.0.0.1:1", TOKEN + " x")]:
        refused("invalid_request", address, token)


@pytest.fixture(scope="module")
def luzd(tmp_path_factory):
    folder = tmp_path_factory.mktemp("lea-net")
    (folder / "config").mkdir()
    none = str(folder / "none")
    (folder / "config" / "settings.json").write_text(json.dumps({
        "images_dir": none, "runtime_dir": str(folder), "crosvm": none, "python": "python",
        "network": {"listen": "127.0.0.1:0", "tls": True}}))
    with pytest.MonkeyPatch.context() as patch:
        patch.setenv("LUZD_DATA_DIR", str(folder / "data"))
        patch.setenv("LUZD_CONFIG_DIR", str(folder / "config"))
        patch.setenv("LUZD_ENDPOINT", rf"\\.\pipe\luzd-python-net-{os.getpid()}-{time.time_ns()}")
        admin = Client.connect("python-test/1.0", luzd=Path(LUZD))
        try:
            network = admin.call("access.list")["network"]
            token = admin.call("access.add", {"name": "python"})["token"]
            yield network, token, admin.call
        finally:
            admin.call("service.shutdown", {"stop_devices": True})
            admin.close()


@needs_luzd
def test_signs_in_with_the_fingerprint_and_with_the_file(luzd):
    network, token, _ = luzd
    for certificate in ({"certificate_sha256": network["certificate_sha256"]},
                        {"certificate_file": network["certificate_file"]}):
        client = Client.connect_network("python-test/1.0", network["listening"], token, **certificate)
        assert client.call("devices.list")["devices"] == []
        with pytest.raises(ApiError) as failure:
            client.call("access.list")
        assert failure.value.kind == "not_permitted"
        client.close()
    refused("unauthorized", network["listening"], "luz_" + "0" * 64,
            certificate_sha256=network["certificate_sha256"])


@needs_luzd
def test_a_token_tells_its_level_and_what_the_client_may_call(luzd):
    network, token, admin_call = luzd
    viewer = admin_call("access.add", {"name": "viewer", "rights": "view"})["token"]
    for given, rights in ((viewer, "view"), (token, "manage")):
        client = Client.connect_network("python-test/1.0", network["listening"], given,
                                        certificate_sha256=network["certificate_sha256"])
        assert client.rights == rights and client.may("devices.list") and not client.may("access.add")
        assert client.may("devices.start") == (rights == "manage")
        if rights == "view":
            with pytest.raises(ApiError) as failure:
                client.call("devices.start", {"device": "Phone 1"})
            assert failure.value.kind == "not_permitted" and "control" in failure.value.message
        client.close()


@needs_luzd
def test_a_server_with_another_certificate_gets_no_byte_of_http(luzd):
    network, token, _ = luzd
    folder = Path(network["certificate_file"]).parent
    # A server with a certificate of its own; which one does not matter, the client is given other pins.
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(folder / "certificate.pem", folder / "key.pem")
    listener = socket.create_server(("127.0.0.1", 0))
    received = []

    def accept():
        # A server of our own that only reads: what arrives after the handshake is what the client sent.
        while True:
            try:
                raw, _ = listener.accept()
            except OSError:
                return
            try:
                with context.wrap_socket(raw, server_side=True) as peer:
                    peer.settimeout(5)
                    received.append(peer.recv(65536))
            except OSError:
                pass

    threading.Thread(target=accept, daemon=True).start()
    address = f"127.0.0.1:{listener.getsockname()[1]}"
    refused("untrusted", address, token, certificate_sha256="0" * 64)
    refused("untrusted", address, token)
    time.sleep(0.5)
    assert not b"".join(received)
    # The control: with the right pin the same server does get the request, so the silence above means something.
    refused("transport", address, token, certificate_sha256=network["certificate_sha256"])
    listener.close()
    assert b"".join(received).startswith(b"GET /lea/1 ")


@needs_luzd
def test_a_change_of_the_network_setting_is_a_lost_connection(luzd):
    network, token, admin_call = luzd
    client = Client.connect_network("python-test/1.0", network["listening"], token,
                                    certificate_sha256=network["certificate_sha256"])
    admin_call("access.set_network", {"listen": network["listening"], "tls": True})
    with pytest.raises(ApiError) as failure:
        for _ in range(50):
            client.call("devices.list", timeout=10)
            time.sleep(0.1)
    assert failure.value.kind == "transport", failure.value
