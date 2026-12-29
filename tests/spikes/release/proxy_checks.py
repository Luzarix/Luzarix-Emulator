# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The check of `block_check.py` for proxies of the service's list (ADR 0049): a running device gets one, the proxy's
address changes under it and while it sleeps, and no socket of the device leads anywhere else.

The proxies are two SOCKS5 servers of this computer that write down what they are asked for. Needs the internet.
"""

from __future__ import annotations

import sys
import time
from pathlib import Path

import psutil

from device_checks import until
from luzarix_emulator import ApiError
from saving_checks import BOOT_ID, START_LIMIT_S, alive, refused_sleep, wake

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "a4-net"))
from proxy_check import Socks5Proxy  # noqa: E402

# nc ends at the end of its input: the input stays open until the answer is there, 6 s at most.
REQUEST = (r"(printf 'GET / HTTP/1.0\r\nHost: example.com\r\n\r\n'; sleep 6.01) "
           "| toybox nc -w 8 example.com 80 | (head -1; pkill -f '^sleep 6.01')")


def started_proxy() -> Socks5Proxy:
    proxy = Socks5Proxy()
    proxy.start()
    proxy.ready.wait(10)
    return proxy


def sockets(device) -> set[str]:
    """The other ends of the network process that carries this device."""
    ends = set()
    for runtime in psutil.process_iter(["name", "cmdline"]):
        if runtime.info["name"] != "luzvm.exe" or device.id not in " ".join(runtime.info["cmdline"] or []):
            continue
        for process in runtime.children(recursive=True):
            if process.name().lower() == "luz-net.exe":
                ends |= {f"{end.raddr.ip}:{end.raddr.port}" for end in process.net_connections("inet") if end.raddr}
    return ends


class Way:
    """Requests of the guest, and which of the proxies they went through."""

    def __init__(self, device) -> None:
        self.device, self.proxies = device, [started_proxy(), started_proxy()]

    def url(self, which: int) -> str:
        return f"socks5://127.0.0.1:{self.proxies[which].port}"

    def used(self) -> dict:
        """One request; `by` are the proxies that were asked for something meanwhile, `else` other ends of sockets."""
        before = [len(proxy.asked) for proxy in self.proxies]
        began = time.time()
        answer = self.device.shell(REQUEST, timeout=60)
        seconds = round(time.time() - began, 1)
        by = [number for number, proxy in enumerate(self.proxies) if len(proxy.asked) > before[number]]
        ours = {f"127.0.0.1:{proxy.port}" for proxy in self.proxies}
        return {"answer": answer, "seconds": seconds, "by": by, "else": sorted(sockets(self.device) - ours)}


def through(seen: dict, which: int) -> bool:
    return "HTTP/1." in seen["answer"] and seen["by"] == [which] and not seen["else"]


def refused_delete(device, proxy: str) -> str:
    try:
        device.client.call("proxies.delete", {"proxy": proxy, "detach": True})
    except ApiError as error:
        return error.kind
    return ""


def proxies(device) -> dict:
    way, call, target = Way(device), device.client.call, {"device": device.id}
    config = call("devices.get", target)["config"]
    listed = call("proxies.add", {"url": way.url(0), "name": "Block check"})["id"]
    seen: dict = {"check": call("proxies.check", {"proxy": listed}, timeout=60)}
    # Android looks for its network for a while after the boot: what fails from here on is the proxy's doing.
    until(lambda: "HTTP/1." in way.used()["answer"], 120)
    behind = {**config, "network": {**config["network"], "proxy_id": listed}}
    try:
        call("devices.update", {**target, "config": behind})
        seen["given"] = way.used()
        call("proxies.update", {"proxy": listed, "url": way.url(1)})
        seen["moved"] = way.used()
        seen["delete"] = refused_delete(device, listed)
        sleeps = not refused_sleep(device)
        android = device.shell(BOOT_ID)
        if sleeps:
            call("devices.suspend", target, timeout=START_LIMIT_S)
        call("proxies.update", {"proxy": listed, "url": way.url(0)})
        if sleeps:
            seen["woke_s"] = wake(device)
            seen["after_sleep"] = alive(device)
        same = device.shell(BOOT_ID) == android != ""      # its proxy, and with it its time zone, is another one now
        seen["moved_back"] = way.used()
    finally:
        call("devices.update", {**target, "config": config})
    seen["direct"] = way.used()
    call("proxies.delete", {"proxy": listed})
    check = seen["check"]
    return {**seen, "expect": {
        "the check finds the way out": check["ok"] and bool(check.get("exit_ip")),
        "a running device gets it": through(seen["given"], 0), "it moves under the device": through(seen["moved"], 1),
        "a used one stays": seen["delete"] == "conflict",
        "it moves back, also while the device sleeps": through(seen["moved_back"], 0), "the same Android": same,
        "taken away again": "HTTP/1." in seen["direct"]["answer"] and not seen["direct"]["by"]}}


CHECKS = {"proxies": proxies}
