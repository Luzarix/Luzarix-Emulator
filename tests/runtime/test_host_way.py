# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The way of a Windows Sandbox to the internet (`tests/spikes/release/host_way.py`), both ends in this process."""

import http.client
import os
import socket
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tests" / "spikes" / "release"))

import host_way  # noqa: E402

BODY = os.urandom(3_000_000)


class Site(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):  # noqa: N802 (the base class's name)
        self.server.seen.append((self.path, dict(self.headers)))
        self.send_response(200)
        self.send_header("Content-Length", str(len(BODY)))
        self.end_headers()
        self.wfile.write(BODY)

    def do_POST(self):  # noqa: N802
        data = self.rfile.read(int(self.headers["Content-Length"]))
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


@pytest.fixture
def site():
    server = ThreadingHTTPServer(("127.0.0.1", 0), Site)
    server.seen = []
    threading.Thread(target=server.serve_forever, daemon=True).start()
    yield server
    server.shutdown()
    server.server_close()


@pytest.fixture
def way(tmp_path, site):
    carrier = host_way.Carrier(tmp_path, reach=lambda host, port: socket.create_connection(site.server_address, 5))
    entrance = host_way.Entrance(tmp_path)
    yield carrier, entrance
    entrance.close()
    carrier.close()


def proxy(entrance) -> http.client.HTTPConnection:
    return http.client.HTTPConnection(*entrance.listener.getsockname(), timeout=20)


def test_a_tunnel_carries_both_directions(way):
    carrier, entrance = way
    line = proxy(entrance)
    line.set_tunnel("downloads.example", 443)
    line.request("POST", "/", body=BODY)
    assert line.getresponse().read() == BODY
    line.request("GET", "/again")   # the same connection goes on
    assert line.getresponse().read() == BODY
    line.close()
    assert carrier.carried == {"downloads.example": 1}


def test_a_plain_request_is_passed_on_as_the_server_expects_it(way, site):
    line = proxy(way[1])
    line.request("GET", "http://plain.example/file?part=1", headers={"Proxy-Connection": "Keep-Alive"})
    assert line.getresponse().read() == BODY
    path, headers = site.seen[0]
    assert path == "/file?part=1" and headers["Host"] == "plain.example"
    assert headers["Connection"] == "close" and "Proxy-Connection" not in headers


def test_an_nsis_setup_leaves_the_encryption_to_the_proxy():
    head = b"GET https://go.example/fwlink/p/?LinkId=2 HTTP/1.0\r\nHost: go.example\r\nAccept: */*\r\n\r\n"
    first = b"GET /fwlink/p/?LinkId=2 HTTP/1.0\r\nHost: go.example\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    assert host_way.asked(head) == ("go.example", 443, first, True)
    assert host_way.asked(b"CONNECT go.example:443 HTTP/1.1\r\n\r\n") == ("go.example", 443, b"", False)


def test_many_connections_at_once(way):
    answers = []

    def fetch():
        line = proxy(way[1])
        line.request("GET", "http://plain.example/")
        answers.append(line.getresponse().read() == BODY)

    threads = [threading.Thread(target=fetch) for _ in range(12)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(30)
    assert answers == [True] * 12


@pytest.mark.parametrize("target", ["127.0.0.1:443", "192.168.1.1:80", "1.1.1.1:22"])
def test_only_the_web_is_reached(tmp_path, target):
    carrier, entrance = host_way.Carrier(tmp_path), host_way.Entrance(tmp_path)
    with socket.create_connection(entrance.listener.getsockname(), 5) as line:
        line.settimeout(20)
        line.sendall(f"CONNECT {target} HTTP/1.1\r\n\r\n".encode())
        assert line.recv(1000).startswith(b"HTTP/1.1 502")
    assert not carrier.carried and sum(carrier.refused.values()) == 1
    entrance.close()
    carrier.close()


def test_an_address_this_computer_does_not_have_is_never_replaced(tmp_path):
    """A VPN that is down has no address: nothing goes out another way."""
    with pytest.raises(OSError):
        host_way.Carrier(tmp_path, source="203.0.113.7")._public("1.1.1.1", 443)


def test_no_carrier_means_no_internet(tmp_path):
    entrance = host_way.Entrance(tmp_path)
    assert not entrance.reaches("downloads.example", limit=0.5)
    entrance.close()
