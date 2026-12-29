# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The device's own network stack, live (ADR 0024): a device behind a local SOCKS5 proxy reaches the internet only
through it.

    python tests/spikes/a4-net/proxy_check.py --luzd PATH_TO_LUZD --adb PATH_TO_ADB [--image ID] [--direct]
        [--listed] [--mobile CC] [--keep]

Runs `luzd` in a fresh data folder (its runtime pack must have `luz-net.exe` next to crosvm), a SOCKS5 proxy on
loopback that logs every destination it is asked for, and a device with `network.proxy` = that proxy (`--direct`: no
proxy). In the guest: Android's network validation, a name looked up (DNS through the proxy over HTTPS), an HTTP
request with `nc`. On the host: every socket of `luz-net` goes to the proxy, nothing else (the leak check), and the
proxy saw the guest's destinations. With `--listed` the proxy comes from the service's list (ADR 0049): it is checked, the
device names it by its id and gets the time zone of its exit (ADR 0053), its address changes while the
device runs. Then LVMP `net.stats` and `net.proxy.set` (to direct and back). Report on stdout (JSON).
"""

from __future__ import annotations

import argparse
import asyncio
import json
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import psutil

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "api"))
import luzd_session  # noqa: E402
from luzd_session import Session, kill_devices, start_luzd  # noqa: E402

NAME = "Proxy check"


class Socks5Proxy(threading.Thread):
    """A SOCKS5 proxy (no authentication, CONNECT and UDP ASSOCIATE) on 127.0.0.1 that records destinations."""

    def __init__(self):
        super().__init__(daemon=True)
        self.port = 0
        self.asked: list = []
        self.ready = threading.Event()

    def run(self):
        asyncio.run(self.main())

    async def main(self):
        server = await asyncio.start_server(self.client, "127.0.0.1", 0)
        self.port = server.sockets[0].getsockname()[1]
        self.ready.set()
        async with server:
            await server.serve_forever()

    async def client(self, reader, writer):
        try:
            head = await reader.readexactly(2)
            await reader.readexactly(head[1])
            writer.write(b"\x05\x00")
            request = await reader.readexactly(4)
            kind = request[3]
            if kind == 1:
                host = socket.inet_ntoa(await reader.readexactly(4))
            elif kind == 3:
                host = (await reader.readexactly((await reader.readexactly(1))[0])).decode()
            else:
                writer.close()
                return
            port = struct.unpack(">H", await reader.readexactly(2))[0]
            if request[1] == 3:
                await self.associate(reader, writer)
                return
            self.asked.append(f"{host}:{port}")
            try:
                up_reader, up_writer = await asyncio.wait_for(asyncio.open_connection(host, port), 10)
            except (OSError, asyncio.TimeoutError):
                writer.write(b"\x05\x05\x00\x01\x00\x00\x00\x00\x00\x00")
                writer.close()
                return
            writer.write(b"\x05\x00\x00\x01\x00\x00\x00\x00\x00\x00")
            await asyncio.gather(self.pump(reader, up_writer), self.pump(up_reader, writer))
        except (asyncio.IncompleteReadError, ConnectionError, OSError):
            writer.close()

    async def associate(self, reader, writer):
        loop = asyncio.get_running_loop()
        proxy = self

        class Relay(asyncio.DatagramProtocol):
            client = None

            def connection_made(self, transport):
                self.transport = transport

            def datagram_received(self, data, addr):
                if addr[0] == "127.0.0.1" and data[:3] == b"\x00\x00\x00" and data[3] == 1:
                    self.client = addr
                    destination = (socket.inet_ntoa(data[4:8]), struct.unpack(">H", data[8:10])[0])
                    proxy.asked.append(f"udp {destination[0]}:{destination[1]}")
                    self.transport.sendto(data[10:], destination)
                elif self.client:
                    header = b"\x00\x00\x00\x01" + socket.inet_aton(addr[0]) + struct.pack(">H", addr[1])
                    self.transport.sendto(header + data, self.client)

        transport, _ = await loop.create_datagram_endpoint(Relay, local_addr=("0.0.0.0", 0))
        port = transport.get_extra_info("sockname")[1]
        writer.write(b"\x05\x00\x00\x01\x7f\x00\x00\x01" + struct.pack(">H", port))
        await reader.read()
        transport.close()

    @staticmethod
    async def pump(reader, writer):
        try:
            while data := await reader.read(65536):
                writer.write(data)
                await writer.drain()
        except (ConnectionError, OSError):
            pass
        finally:
            writer.close()


def adb(adb_exe: Path, serial: str, *args: str, timeout: float = 30) -> str:
    result = subprocess.run([str(adb_exe), "-s", serial, *args], capture_output=True, text=True, timeout=timeout)
    return (result.stdout + result.stderr).strip()


def luz_net_sockets(service_pid: int) -> list:
    """Remote ends of the sockets of the luz-net processes under this run's service (another one's are not ours)."""
    remotes = []
    for process in psutil.Process(service_pid).children(recursive=True):
        if process.name().lower() == "luz-net.exe":
            for conn in process.net_connections(kind="inet"):
                if conn.raddr:
                    remotes.append(f"{conn.raddr.ip}:{conn.raddr.port}")
    return remotes


def guest_rx_bytes(adb_exe: Path, serial: str) -> int:
    """Bytes received by every interface of the guest but loopback (/proc/net/dev)."""
    total = 0
    for line in adb(adb_exe, serial, "shell", "cat /proc/net/dev").splitlines()[2:]:
        name, _, numbers = line.partition(":")
        if name.strip() != "lo" and numbers.split():
            total += int(numbers.split()[0])
    return total


def download(adb_exe: Path, serial: str, megabytes: int) -> dict:
    """A download of `megabytes` in the guest, in the background; its rate from the guest's receive counter."""
    size = megabytes * 1_000_000
    request = f"GET /__down?bytes={size} HTTP/1.0" + r"\r\nHost: speed.cloudflare.com\r\n\r\n"
    before = guest_rx_bytes(adb_exe, serial)
    adb(adb_exe, serial, "shell", f"nohup sh -c \"(printf '{request}'; sleep 200) | toybox nc -w 10 "
        f"speed.cloudflare.com 80 > /dev/null\" > /dev/null 2>&1 &")
    samples, first = [], None
    deadline = time.time() + 180
    while time.time() < deadline:
        received = guest_rx_bytes(adb_exe, serial) - before
        now = time.time()
        if received > 100_000 and first is None:
            first = (now, received)
        samples.append((now, received))
        if received >= size:
            break
        time.sleep(1)
    adb(adb_exe, serial, "shell", "pkill -f 'toybox nc' ; pkill -f 'sleep 200'")
    if first is None or len(samples) < 2:
        return {"bytes": samples[-1][1] if samples else 0, "mbit_s": None}
    end_time, end_bytes = samples[-1]
    seconds = max(end_time - first[0], 0.001)
    return {"bytes": end_bytes, "seconds": round(seconds, 1),
            "mbit_s": round((end_bytes - first[1]) * 8 / seconds / 1e6, 1)}


def other_proxy_while_running(cli: Session, listed: str, folder: Path, first: str, http) -> dict:
    """The proxy of the list gets another address while the device runs; `http` makes a request in the guest."""
    other = Socks5Proxy()
    other.start()
    other.ready.wait(10)
    kept = " ".join(path.read_text(encoding="utf-8") for path in folder.rglob("device.json"))
    result = {"port": other.port, "address_in_device_json": first in kept}
    cli.call("proxies.update", {"proxy": listed, "url": f"socks5://127.0.0.1:{other.port}"})
    result["http"], result["proxy_saw"] = http(), sorted(set(other.asked))[:40]
    try:
        cli.call("proxies.delete", {"proxy": listed, "detach": True})
        result["delete"] = "deleted"
    except Exception as error:  # noqa: BLE001 - the refusal is the result
        result["delete"] = str(error)
    result["ok"] = bool("HTTP/1." in result["http"] and other.asked and result["delete"] != "deleted"
                        and not result["address_in_device_json"])
    return result


def region(adb_exe: Path, serial: str, root: Path) -> dict:
    """What Android goes by after the boot (ADR 0053): its time zone, and the place kept for the device."""
    place = next((root / "data").rglob("location.json"), None)
    return {"time_zone": adb(adb_exe, serial, "shell", "getprop persist.sys.timezone"),
            "clock": adb(adb_exe, serial, "shell", "date '+%z'"),
            "place": json.loads(place.read_text(encoding="utf-8")) if place else None}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--luzd", type=Path, required=True)
    parser.add_argument("--adb", type=Path, required=True)
    parser.add_argument("--image")
    parser.add_argument("--direct", action="store_true", help="no proxy: the stack opens connections directly")
    parser.add_argument("--listed", action="store_true", help="the proxy is one of the service's list")
    parser.add_argument("--keep", action="store_true", help="keep the device and its folder for a look afterwards")
    parser.add_argument("--mobile", metavar="CC", help="a mobile network of this country instead of Wi-Fi")
    parser.add_argument("--download", type=int, metavar="MB", help="also time a download of MB megabytes in the guest")
    args = parser.parse_args()
    proxy = Socks5Proxy()
    proxy.start()
    proxy.ready.wait(10)
    root = Path(tempfile.mkdtemp(prefix="luzd-proxy-"))
    result: dict = {"data": str(root), "proxy": None if args.direct else f"socks5://127.0.0.1:{proxy.port}"}
    service = start_luzd(args.luzd, root)
    sockets_seen: set = set()
    try:
        cli = Session("proxy-check/0.1", versions=["1.9"])
        image = args.image or cli.call("images.list")["images"][-1]["id"]
        network = {"mode": "mobile", "country": args.mobile} if args.mobile else {"mode": "wifi"}
        listed = None
        if args.listed:
            listed = network["proxy_id"] = cli.call("proxies.add", {"url": result["proxy"]})["id"]
            result["check"] = cli.call("proxies.check", {"proxy": listed})
        elif not args.direct:
            network["proxy"] = result["proxy"]
        config = {"luz_config": "1.4", "profile": "testing", "image": {"id": image}, "display": {"keep_on": True},
                  "network": network}
        cli.call("devices.create", {"name": NAME, "config": config})
        info = cli.call("devices.start", {"device": NAME})
        cli.wait_state("running", 300)
        serial = f"127.0.0.1:{info['adb_port']}"
        subprocess.run([str(args.adb), "connect", serial], capture_output=True, timeout=30)
        # The agent sets the guest's address up after the boot (network.setup); the gateway answers ping from luz-net.
        started = time.time()
        while time.time() - started < 180:
            sockets_seen.update(luz_net_sockets(service.pid))
            if "1 received" in adb(args.adb, serial, "shell", "ping -c1 -W2 10.0.2.2 2>&1"):
                break
            time.sleep(3)
        result["gateway_after_s"] = round(time.time() - started, 1)
        validated = ""
        while time.time() - started < 300:
            sockets_seen.update(luz_net_sockets(service.pid))
            validated = adb(args.adb, serial, "shell",
                            "dumpsys connectivity | grep 'Capabilities:' | grep -m1 -o -w VALIDATED")
            if validated.strip() == "VALIDATED":
                break
            time.sleep(3)
        result["validated"] = validated.strip() == "VALIDATED"
        result["region"] = region(args.adb, serial, root)
        result["validated_after_s"] = round(time.time() - started, 1)
        result["dns"] = adb(args.adb, serial, "shell", "ping -c1 -W2 example.com 2>&1 | head -1")
        # nc ends at the end of its input: keep it open while the answer comes.
        request = ("(printf 'GET / HTTP/1.0\\r\\nHost: example.com\\r\\n\\r\\n'; sleep 6) "
                   "| toybox nc -w 8 example.com 80 | head -1")
        result["http"] = adb(args.adb, serial, "shell", request, timeout=40)
        if args.download:
            result["download"] = download(args.adb, serial, args.download)
        sockets_seen.update(luz_net_sockets(service.pid))
        result["stats"] = cli.call("device.call", {"device": NAME, "method": "net.stats"})
        allowed = {f"127.0.0.1:{proxy.port}"}
        if listed:
            result["listed"] = other_proxy_while_running(
                cli, listed, root, f"127.0.0.1:{proxy.port}", lambda: adb(args.adb, serial, "shell", request, timeout=40))
            sockets_seen.update(luz_net_sockets(service.pid))
            allowed.add(f"127.0.0.1:{result['listed']['port']}")
        elif not args.direct:
            cli.call("device.call", {"device": NAME, "method": "net.proxy.set", "params": {"upstream": None}})
            result["direct_http"] = adb(args.adb, serial, "shell", request, timeout=40)
            cli.call("device.call", {"device": NAME, "method": "net.proxy.set",
                                     "params": {"upstream": {"kind": "socks5", "host": "127.0.0.1", "port": proxy.port}}})
        result["proxy_saw"] = sorted(set(proxy.asked))[:40]
        result["luz_net_sockets"] = sorted(sockets_seen)
        result["leaks"] = [] if args.direct else sorted(s for s in sockets_seen if s not in allowed)
        wanted = result.get("check", {}).get("time_zone")
        zone_ok = args.mobile or not wanted or result["region"]["time_zone"] == wanted
        result["ok"] = bool(result["validated"] and "HTTP/1." in result["http"] and not result["leaks"]
                            and (args.direct or proxy.asked) and (not listed or result["listed"]["ok"]) and zone_ok)
        cli.call("devices.stop", {"device": NAME, "force": True})
        if not args.keep:
            cli.call("devices.delete", {"device": NAME, "force": True})
        cli.call("service.shutdown", {"stop_devices": True})
        service.wait(30)
        return 0 if result["ok"] else 1
    finally:
        print(json.dumps(result, indent=2), flush=True)
        if service.poll() is None:
            service.kill()
        kill_devices(root)


if __name__ == "__main__":
    sys.exit(main())
