# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What a release pair does when something goes wrong: programs end, transfers break off, the device's disk is full.

    python tests/spikes/release/failure_check.py --programs FOLDER --pack FOLDER --images FOLDER --image ID --work FOLDER
        [--only runtime_ended,streams]

One device on a `luzd` of its own, as `image_check.py`. Processes are ended by their id, and only those this check
started. `LUZ_CHECK_WHIP` names a WHIP address for `streams` (without it every stream ends at a server that refuses).
"""

from __future__ import annotations

import os
import shutil
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

import psutil

import block_check
import device_checks
import service_runs
import transfer_breaks
from block_check import ApiError, Device
from device_checks import until

AGENT = "luzarix-agentd"
# Windows takes back the memory of a killed virtual machine for up to 13 s on a busy computer.
GONE_WITHIN = 30
EVENTS = (*block_check.EVENTS, "stream.state", "image.prepare_progress", "image.updated")


class Bench:
    """The device all checks share; it runs when a check asks for it."""

    def __init__(self, options, root: Path):
        self.service = service_runs.Service(options, root, EVENTS)
        self.info = self.service.create("Failure", display={"keep_on": True})  # behind the lock screen Android has no input method
        self.device: Device | None = None

    def running(self) -> Device:
        if self.state()["state"] != "running" or self.device is None:
            self.device, _ = self.service.run(self.info)
        return self.device

    def state(self) -> dict:
        return self.service.client.call("devices.get", {"device": self.info["id"]})

    def folder(self) -> Path:
        return self.service.root / "data" / "devices" / self.info["id"]


def end_one(bench: Bench, pick) -> dict:
    """Ends one process of the running device; everything else of it has to go, and the service has to notice."""
    bench.running()
    family = service_runs.family(bench.folder())
    names = sorted(process.name() for process in family)
    pick(family).kill()
    ended = time.time()
    told = until(lambda: bench.state()["state"] == "stopped", GONE_WITHIN, 0.1)
    gone = until(lambda: not service_runs.alive(family), GONE_WITHIN, 0.1) and round(time.time() - ended, 1)
    left = [f"{process.name()} {process.pid}" for process in service_runs.alive(family)]
    after = bench.state()
    bench.running()
    return {"processes": names, "gone_after_s": gone, "left": left, "told_after_s": told, "error": after.get("error"),
            "expect": {"nothing left": not left, "the service says so": told is not None,
                       "with a reason": bool(after.get("error")), "starts again": True}}


def boot_ended(bench: Bench) -> dict:
    """The virtual machine ends while Android starts: the client is told why."""
    client = bench.service.client
    client.call("devices.start", {"device": bench.info["id"]}, timeout=600)
    booting = until(lambda: (bench.state().get("progress") or {}).get("percent", 0) >= 10, 600, 0.5)
    family = service_runs.family(bench.folder())
    next(process for process in family if process.name() == "crosvm.exe").kill()
    told = until(lambda: bench.state()["state"] == "stopped", 60, 0.2)
    after = bench.state()
    log = (bench.folder() / "runtime.jsonl").read_text(encoding="utf-8")
    return {"booting_after_s": booting, "told_after_s": told, "error": after.get("error"),
            "expect": {"it was starting": booting is not None and not after.get("boot_ms"), "told": told is not None,
                       "with a reason": "ended on its own before Android" in (after.get("error") or ""),
                       "in the log": '"level":"error"' in log, "nothing left": not service_runs.alive(family)}}


def too_much_memory(bench: Bench) -> dict:
    """64 GiB, which nothing here touches: the start is refused, or the device ends with a reason."""
    client, info = bench.service.client, bench.service.create("Too large", memory={"size_mib": 65536})
    try:
        client.call("devices.start", {"device": info["id"]}, timeout=600)
        until(lambda: client.call("devices.get", {"device": info["id"]})["state"] == "stopped", 120, 0.5)
        kind, said = "started", client.call("devices.get", {"device": info["id"]}).get("error") or ""
    except ApiError as error:
        kind, said = error.kind, error.message
    client.call("devices.delete", {"device": info["id"]})
    return {"kind": kind, "said": said, "expect": {"refused": kind == "resource", "in plain words":
                                                   "not enough free memory: the device needs 65536 MiB" in said}}


def runtime_ended(bench: Bench) -> dict:
    return end_one(bench, lambda family: family[0])


def vm_ended(bench: Bench) -> dict:
    return end_one(bench, lambda family: next(p for p in family if p.name() == "crosvm.exe"))


def service_ended(bench: Bench) -> dict:
    """The device outlives its service; the next one takes it over."""
    device = bench.running()
    family = service_runs.family(bench.folder())
    bench.service.kill()
    time.sleep(2)
    alive = len(service_runs.alive(family)) == len(family)
    bench.service.start()
    taken = until(lambda: bench.state()["state"] == "running", 20, 0.2)
    device = bench.device = Device(bench.service.client, bench.info, bench.service.root)
    device.connect_adb()
    same = service_runs.family(bench.folder())[0].pid == family[0].pid
    copied = device_checks.files(device)["expect"]
    bench.service.stop(bench.info)
    left = service_runs.alive(family)
    return {"processes": len(family), "taken_over_after_s": taken, "transfer": copied,
            "expect": {"the device goes on": alive, "taken over": taken is not None and same,
                       "works": all(copied.values()), "stops": not left}}


def takes_text(device: Device) -> bool:
    """The input method is with the agent: it asks for it every 2 s, and until then a client hears `guest_unavailable`."""
    try:
        device.call("agent.clipboard.set", {"text": ""})
        return True
    except ApiError as error:
        if error.kind != "guest_unavailable":
            raise
        return False


def agent_ended(bench: Bench) -> dict:
    device = bench.running()
    until(lambda: device.call("agent.health")["connected"], 60)
    device.client.call("device.subscribe", {"device": device.id, "events": ["agent.health_changed", "display.changed"]})
    first = device.shell(f"su 0 pidof {AGENT}")
    service_runs.forget_events(device.client)
    device.shell(f"su 0 kill -9 {first}")
    lost = service_runs.wait_event(device.client, "agent.health_changed", lambda e: not e["connected"], 15)
    back = until(lambda: device.call("agent.health")["connected"], 30, 0.2)
    second = device.shell(f"su 0 pidof {AGENT}")
    input_back = until(lambda: takes_text(device), 10, 0.2)
    text = device_checks.clipboard(device)["expect"]
    turned = device_checks.rotation(device)["expect"]
    event = service_runs.wait_event(device.client, "display.changed", lambda e: True, 5)
    copied = device_checks.files(device)["expect"]
    return {"pids": [first, second], "back_after_s": back, "input_method_after_s": input_back, "issues": device.call("vm.health")["issues"],
            "expect": {"told": lost is not None, "back": back is not None and first != second,
                       "clipboard": text["same text"], "rotation": all(turned.values()), "events": event is not None,
                       "transfers": all(copied.values())}}


class Refusing(BaseHTTPRequestHandler):
    """A WHIP server that takes no stream."""

    def do_POST(self) -> None:  # noqa: N802
        self.send_error(503)

    def log_message(self, *_: object) -> None:
        pass


def settled_handles(processes: list, most: list | None = None) -> tuple:
    """How many handles each process has. A closed encoder is released two seconds later, so the count is taken after
    that, or, with `most`, once none has more."""
    time.sleep(3)
    if most:
        until(lambda: all(p.num_handles() <= limit for p, limit in zip(processes, most)), 10, 0.5)
    return tuple(process.num_handles() for process in processes)


def streams(bench: Bench) -> dict:
    device, wanted = bench.running(), os.environ.get("LUZ_CHECK_WHIP")
    server = HTTPServer(("127.0.0.1", 0), Refusing)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    runtime = service_runs.family(bench.folder())[0]
    luzd = psutil.Process(bench.service.process.pid)
    counted = [luzd, runtime]
    handles, reasons, states = [settled_handles(counted)], [], []
    for number in range(20):
        service_runs.forget_events(device.client)
        url = wanted if wanted and number % 4 else f"http://127.0.0.1:{server.server_port}/whip"
        stream = device.client.call("stream.start", {"device": device.id, "url": url})
        if wanted and number % 2:
            live = service_runs.wait_event(device.client, "stream.state", lambda e: e["state"] in ("live", "ended"), 20)
            states.append((live or {}).get("state"))
        try:
            device.client.call("stream.stop", {"stream": stream["id"]})
        except ApiError as error:
            reasons.append(error.kind)                       # the server's refusal ended it before
            continue
        ended = service_runs.wait_event(device.client, "stream.state", lambda e: e["state"] == "ended", 20)
        reasons.append((ended or {}).get("reason", "no end"))
        if number == 3:
            handles.append(settled_handles(counted))
    server.shutdown()
    left = device.client.call("stream.list")["streams"]
    handles.append(settled_handles(counted, [count + 31 for count in handles[1]]))
    grown = [after - before for before, after in zip(handles[1], handles[-1])]
    return {"reasons": reasons, "live": states, "handles_of_luzd_and_luzvm": handles, "left": left,
            "expect": {"all ended": "no end" not in reasons, "none left": not left, "handles": max(grown) < 32,
                       "some were live": not wanted or "live" in states}}


def prepare(bench: Bench) -> dict:
    """A preparation whose service ends, one that is cancelled, and one that is let through."""
    service, folder = bench.service, bench.service.root / "data" / "prepared"
    if bench.state()["state"] != "stopped":
        service.stop(bench.info)
    first = service_runs.Preparing(service)
    began, family = first.booting(), service_runs.family(folder)
    service.kill()
    service.start()
    gone = until(lambda: not service_runs.alive(family) and not service_runs.inside(folder), 60, 0.2)
    second = service_runs.Preparing(service)
    again, others = second.booting(), service_runs.family(folder)
    service.client.call("images.prepare_cancel", {"image": service.options.image})
    ended = second.result(60)
    clean = until(lambda: not service_runs.alive(others) and not service_runs.inside(folder), 10, 0.2)
    third = service_runs.Preparing(service).result(900)
    kept = service_runs.inside(folder)
    return {"processes": [len(family), len(others)], "gone_after_s": gone, "cancelled": ended, "clean_after_s": clean,
            "third": third, "kept": kept,
            "expect": {"both were booting": began and again and bool(family) and bool(others),
                       "nothing left of the first": gone is not None, "cancelled": ended == "cancelled",
                       "nothing left of the second": clean is not None, "the third": third == "done",
                       "only its disk": len(kept) == 3}}


CHECKS = {check.__name__: check for check in (boot_ended, too_much_memory, runtime_ended, vm_ended, agent_ended, streams,
                                              transfer_breaks.cancelled, transfer_breaks.disk_full,
                                              transfer_breaks.stopped_inside, service_ended, prepare)}


def main() -> int:
    options = block_check.read_options()
    root = options.work / "failure-check"
    shutil.rmtree(root, ignore_errors=True)
    bench = Bench(options, root)
    return service_runs.report(root, CHECKS, options, bench, bench.service)


if __name__ == "__main__":
    sys.exit(main())
