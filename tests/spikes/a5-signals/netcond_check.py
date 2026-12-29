# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A5: network conditions on the board.

Boots IMAGE_DIR on a mobile network (4G: `auto` applies LTE figures), serves a payload on the host
(reached from the guest at 10.0.2.2 through slirp) and measures in the guest, per preset (LVMP
`net.conditions.set`): ping round trip to the gateway and the download rate with `nc` from the host's
own address. JSON report.
Usage: python netcond_check.py IMAGE_DIR [mobile|wifi]   (shell TCP has no route on the mobile network;
the download is measured in the wifi mode, the same qdiscs shape both)
"""

import json
import re
import socket
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from spike_device import SpikeDevice  # noqa: E402

NETWORKS = {"mobile": {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}}, "wifi": {"mode": "wifi"}}


def host_address() -> str:
    """The host's own address on its default route (slirp does not let the guest reach 10.0.2.2)."""
    probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        probe.connect(("8.8.8.8", 53))
        return probe.getsockname()[0]
    finally:
        probe.close()


def serve(size_by_port: dict) -> int:
    server = socket.socket()
    server.bind(("0.0.0.0", 0))
    server.listen(4)
    port = server.getsockname()[1]

    def run():
        while True:
            client, _ = server.accept()
            try:
                client.sendall(b"x" * size_by_port["size"])
            finally:
                client.close()
    threading.Thread(target=run, daemon=True).start()
    return port


def measure(device: SpikeDevice, port: int, host: str) -> dict:
    ping = device.shell("ping -c 4 -i 0.3 -W 3 10.0.2.2 2>&1 | tail -2")
    rtt = re.search(r"= [\d.]+/([\d.]+)/", ping)
    timed = device.shell(f"toybox time -p sh -c 'toybox nc -4 -w 30 {host} {port} | wc -c' 2>&1")
    result = {"ping_avg_ms": float(rtt.group(1)) if rtt else None, "ping": ping.splitlines()[-1:] if ping else []}
    size = re.search(r"^\s*(\d+)\s*$", timed, re.M)
    real = re.search(r"real\s+([\d.]+)", timed)
    if size and real:
        seconds = float(real.group(1))
        result.update(bytes=int(size.group(1)), seconds=seconds,
                      kbps=round(int(size.group(1)) * 8 / 1000 / max(seconds, 0.001), 1))
    return result


def main(image_dir: str, mode: str = "mobile") -> dict:
    report = {}
    payload = {"size": 2_000_000}
    port = serve(payload)
    device = SpikeDevice(image_dir, adb_port=6770, name="a5-netcond", network=NETWORKS[mode])
    try:
        device.start()
        time.sleep(40)
        lvmp = device.client
        report["status_auto"] = lvmp.call("net.conditions.status")
        host = host_address()
        report["host"] = host
        report["auto_lte"] = measure(device, port, host)
        for preset, size in (("edge", 60_000), ("umts", 400_000), ("offline", 10_000), ("none", 2_000_000)):
            payload["size"] = size
            report[f"set_{preset}"] = lvmp.call("net.conditions.set", {"preset": preset})["applied"]
            time.sleep(2)
            report[preset] = measure(device, port, host)
        report["qdisc"] = device.shell("su 0 tc qdisc show dev buried_eth0").splitlines()
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    finally:
        device.stop()
    return report


if __name__ == "__main__":
    print(json.dumps(main(*sys.argv[1:3]), indent=2, ensure_ascii=False))
