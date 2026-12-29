# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Who may do what: a client over the network (ADR 0031), and a device whose root is switched off (ADR 0030).

    python tests/spikes/release/rights_check.py --programs FOLDER --pack FOLDER --images FOLDER --image ID --work FOLDER
        [--only entry,messages,crowd,methods,removal,root,prepared_root]

A `luzd` of its own that listens on 127.0.0.1 with TLS. `entry`, `messages`, `crowd`, `methods` and `removal` need no
device: the methods of lea/1 and LVMP come from the schemas, their params are made from the schemas too, and they name a
device that does not exist, so an allowed one answers `not_found` and does nothing. `root` and `prepared_root` start one.
"""

from __future__ import annotations

import json
import shutil
import socket
import sys
import time
from pathlib import Path

import block_check
import device_checks
import service_runs
import socket_client
from block_check import ADB, HIDDEN, ApiError, Client, Device
from socket_client import Socket, sample

DOCS = Path(__file__).resolve().parents[3] / "docs"
PAGE = "https://panel.example"
# ADR 0031, "What a remote client may not do". A method whose params name a path has to be here as well (`methods`).
REFUSED = {"service.shutdown", "access.list", "access.add", "access.remove", "access.set_network", "images.import",
           "layers.add", "layers.check", "layers.build", "layers.build_cancel", "device.endpoint", "devices.diagnose"}
REFUSED_IN_DEVICE = {"session.hello", "display.screenshot", "display.frames", "display.stream.start",
                     "display.stream.stop", "display.window.open", "display.window.close", "app.install", "file.put",
                     "transfer.cancel", "snapshot.save", "snapshot.load", "snapshot.delete", "snapshot.golden.prepare",
                     "audio.input.set", "camera.source.set", "camera.webcams", "audio.listen", "agent.trace"}
PATHS = {"path", "file", "files", "folder", "pipe"}
IN_THE_DEVICE = {"agent.package.read"}                       # its `file` is one of an app, checked by the agent


class Bench:
    def __init__(self, options, root: Path):
        with socket.socket() as free:
            free.bind(("127.0.0.1", 0))
            self.port = free.getsockname()[1]
        network = {"listen": f"127.0.0.1:{self.port}", "tls": True, "origins": [PAGE], "hosts": ["pc.example"]}
        self.service = service_runs.Service(options, root, block_check.EVENTS, {"network": network})
        self.client = self.service.client
        self.access = self.client.call("access.list")["network"]
        self.token = self.client.call("access.add", {"name": "check"})["token"]

    def socket(self, **request) -> Socket:
        return Socket(self.port, **{"token": self.token, **request})

    def remote(self, token: str | None = None, **more) -> Client:
        return Client.connect_network("rights-check/1", f"127.0.0.1:{self.port}", token or self.token,
                                      **{"certificate_sha256": self.access["certificate_sha256"], **more})

    def works(self) -> bool:
        """The service still answers, on the pipe and over the network."""
        return bool(self.client.call("service.info")) and bool(self.remote().call("service.info"))


def refusal(work) -> str:
    try:
        work()
    except ApiError as error:
        return error.kind
    return ""


def entry(bench: Bench) -> dict:
    removed = bench.client.call("access.add", {"name": "removed"})["token"]
    bench.client.call("access.remove", {"name": "removed"})
    protocols = f"lea.1, lea.token.{bench.token}"
    wanted = {
        "right token": (101, {}), "no token": (401, {"token": None}), "wrong token": (401, {"token": "luz_" + "0" * 64}),
        "removed token": (401, {"token": removed}), "half a token": (401, {"token": bench.token[:40]}),
        "another scheme": (401, {"token": None, "headers": {"Authorization": f"Basic {bench.token}"}}),
        "token in the address": (400, {"token": None, "path": f"/lea/1?token={bench.token}"}),
        "two tokens": (400, {"headers": {"Sec-WebSocket-Protocol": protocols}}),
        "as a browser": (101, {"token": None, "headers": {"Sec-WebSocket-Protocol": protocols, "Origin": PAGE}}),
        "foreign page": (403, {"headers": {"Origin": "https://evil.example"}}),
        "page without a name": (403, {"headers": {"Origin": "null"}}),
        "page that begins alike": (403, {"headers": {"Origin": PAGE + ".evil.example"}}),
        "foreign host": (403, {"host": "evil.example"}), "known host": (101, {"host": "pc.example"}),
        "another path": (404, {"path": "/"}), "huge header": (431, {"headers": {"X-Padding": "x" * 20000}}),
    }
    seen, answers = {}, []
    for name, (_, request) in wanted.items():
        opened = bench.socket(**request)
        seen[name] = opened.status
        answers.append(opened.answer)
        opened.close()
    plain = Socket(bench.port, token=bench.token, tls=False)
    pin = refusal(lambda: bench.remote(certificate_sha256="0" * 64))
    stranger = refusal(lambda: bench.remote(certificate_sha256=None))
    log = (bench.service.root / "data" / "luzd.log").read_text(encoding="utf-8", errors="replace")
    return {"seen": seen, "plain_text": plain.answer[:60], "another_certificate": pin, "no_certificate": stranger,
            "expect": {**{name: seen[name] == status for name, (status, _) in wanted.items()},
                       "plain text gets no HTTP": not plain.answer.startswith("HTTP"),
                       "another certificate": pin == "untrusted", "unknown certificate": stranger == "untrusted",
                       "no answer names the token": not any(bench.token in answer for answer in answers),
                       "nor does the log": "luz_" not in log, "works": bench.works()}}


def messages(bench: Bench) -> dict:
    def first(text: str | bytes, hello: bool = True, **more) -> str:
        """The error of the answer, or how the connection ended."""
        with bench.socket() as opened:
            if hello:
                opened.hello()
            opened.send(text, **more)
            return opened.outcome()

    call = {"jsonrpc": "2.0", "id": 7, "method": "service.info"}
    wanted = {
        "no JSON": ("parse_error", first("{")), "deep JSON": ("parse_error", first("[" * 200_000)),
        "a list": ("invalid_request", first("[1, 2]")), "no id": ("invalid_request", first('{"method": "service.info"}')),
        "before hello": ("invalid_request", first(json.dumps(call), hello=False)),
        "unknown method": ("method_not_found", first(json.dumps({**call, "method": "devices.explode"}))),
        "unknown member": ("invalid_params", first(json.dumps({**call, "method": "devices.get", "params":
                                                               {"device": "nobody", "more": 1}}))),
        "bytes": ("closed 1002", first(b"\0\1", kind=2)), "not UTF-8": ("closed 1002", first(b"\xff\xfe", kind=1)),
        "not masked": ("closed 1002", first(json.dumps(call), masked=False)),
        "4 MiB and more": ("closed 1009", first("x" * ((4 << 20) + 1))),
        "a length without data": ("closed 1009", first(b"", length=1 << 62)),
        "much before hello": ("closed 1008", first(" " * 70_000, hello=False)),
    }
    with bench.socket() as opened:
        opened.hello()
        for number in range(200):
            opened.send(json.dumps({**call, "id": number, "method": "images.list"}))
        kinds = [opened.outcome() for _ in range(200)]
    # An answer kept for one client is not given to another that names the same request.
    bench.client.call("access.list", request_id="same")
    other = bench.remote().call("service.info", request_id="same")
    return {"seen": {name: seen for name, (_, seen) in wanted.items()}, "flood": sorted(set(kinds)),
            "expect": {**{name: seen == right for name, (right, seen) in wanted.items()},
                       "a flood is answered": set(kinds) <= {"result", "busy"} and "result" in kinds,
                       "kept answers are apart": "server" in other, "works": bench.works()}}


def crowd(bench: Bench) -> dict:
    """100 connections that say nothing, then 100 that signed in."""
    silent = [socket_client.connect(bench.port) for _ in range(100)]
    pipe = bool(bench.client.call("service.info"))
    time.sleep(11)
    ended = sum(socket_client.ended(one) for one in silent)
    after = bench.works()
    held = []
    for _ in range(100):
        try:
            one = bench.socket()
            one.hello()
            held.append(one)
        except OSError:
            break
    pipe = pipe and bool(bench.client.call("service.info"))
    for one in [*silent, *held]:
        one.close()
    back = device_checks.until(bench.works, 10)
    return {"silent_ended": ended, "signed_in": len(held), "back_after_s": back,
            "expect": {"the pipe works meanwhile": pipe, "the silent ones end": ended == 100, "then others get in": after,
                       "at most 64": 32 <= len(held) <= 64, "places come back": back is not None}}


def methods(bench: Bench) -> dict:
    """Every method of both contracts, over the network."""
    remote = bench.remote()
    service, device = (json.loads((DOCS / name).read_text(encoding="utf-8"))
                       for name in ("api.schema.json", "lvmp.schema.json"))
    wrong, named, answers = [], [], {}

    def judge(name: str, params: object, refused: bool, call) -> None:
        kind = refusal(call) or "done"
        answers.setdefault(kind, []).append(name)
        if (kind == "not_permitted") != refused or kind == "invalid_params":
            wrong.append(f"{name}: {kind}")
        if PATHS & set(params or {}) and not refused and name.split(" ")[-1] not in IN_THE_DEVICE:
            named.append(name)

    for name, entry_ in service["x-lea-methods"].items():
        if name in ("session.hello", "device.call"):
            continue
        params = sample(service, entry_["params"], everything=True)
        if name == "device.subscribe":
            params["events"] = ["vm.state_changed"]           # an event without a row is refused, as a method is
        judge(name, params, name in REFUSED, lambda n=name, p=params: remote.call(n, p, timeout=300))
    for name, entry_ in device["x-lvmp-methods"].items():
        params = sample(device, entry_["params"], everything=True)
        whole = {"device": "nobody", "method": name, **({"params": params} if params is not None else {})}
        judge(f"device.call {name}", params, name in REFUSED_IN_DEVICE, lambda w=whole: remote.call("device.call", w))
    later = refusal(lambda: remote.call("device.call", {"device": "nobody", "method": "later.method"}))
    listed, known = set(remote.hello["methods"]), set(service["x-lea-methods"])
    return {"answers": answers, "wrong": wrong, "paths": named, "unknown": later,
            "expect": {"as decided": not wrong, "no path of this computer": not named, "unknown": later == "not_permitted",
                       "hello lists the allowed": listed == known - REFUSED, "works": bench.works()}}


def removal(bench: Bench) -> dict:
    """A removed token ends its connections, a call on it gets nothing any more; others stay."""
    token = bench.client.call("access.add", {"name": "stolen"})["token"]
    stolen, own = bench.remote(token), bench.remote()
    worked = bool(stolen.call("devices.list"))
    bench.client.call("access.remove", {"name": "stolen"})
    ended = device_checks.until(stolen.closed.is_set, 5, 0.05)
    again = refusal(lambda: bench.remote(token))
    return {"ended_after_s": ended, "again": again,
            "expect": {"worked": worked, "ended": ended is not None, "not again": again == "unauthorized",
                       "others stay": bool(own.call("service.info"))}}


def become_root(device: Device) -> dict:
    """`adb root` 20 times quickly, then while a shell sets the property all the time: who the shell is meanwhile."""
    def users(rounds: int) -> list[str]:
        seen = set()
        for _ in range(rounds):
            block_check.subprocess.run([*ADB, "-s", device.serial, "root"], capture_output=True, timeout=30,
                                       creationflags=HIDDEN)
            for _ in range(3):
                seen.add(device.shell("id -u"))
        block_check.subprocess.run([*ADB, "connect", device.serial], capture_output=True, timeout=30, creationflags=HIDDEN)
        return sorted(seen - {""})

    quick = users(20)
    device_checks.until(lambda: device.shell("id -u") != "", 20)
    device.shell("nohup sh -c 'n=0; while [ $n -lt 3000 ]; do setprop service.adb.root 1; n=$((n+1)); done' "
                 ">/dev/null 2>&1 &")
    pressed = users(20)
    device_checks.until(lambda: device.shell("id -u") != "", 60)
    return {"quick": quick, "pressed": pressed, "after": device.shell("id -u"), "su": device.shell("su 0 id 2>&1")}


def root(bench: Bench, prepared: bool = False) -> dict:
    service = bench.service
    info = service.create("No root" + (" from a prepared disk" if prepared else ""), root=False)
    device, _ = service.run(info)
    device_checks.until(lambda: device.call("agent.health")["connected"], 60)
    seen = become_root(device)
    (device.folder / "report.json").touch()                  # `install` offers it as a file that is no APK
    copied, installed = device_checks.files(device)["expect"], device_checks.install(device)["expect"]
    remote = bench.remote(events=["device.event"])
    over = {method: refusal(lambda m=method, p=params: remote.call("device.call", {"device": device.id, "method": m,
                                                                                  "params": p}))
            for method, params in (("vm.status", {}), ("agent.ui.tree", {}), ("file.put", {"file": __file__}))}
    service.stop(info)
    made = service.client.call("devices.get", {"device": info["id"]}).get("prepared")
    return {**seen, "from_prepared": made, "copied": copied, "installed": installed, "over_the_network": over,
            "expect": {"never root": seen["quick"] == ["2000"], "not under pressure": "0" not in seen["pressed"],
                       "no su": "uid=0" not in seen["su"], "files": service_runs.whole(copied),
                       "apps": service_runs.whole(installed), "from where": bool(made) == prepared,
                       "over the network": over == {"vm.status": "", "agent.ui.tree": "", "file.put": "not_permitted"}}}


def prepared_root(bench: Bench) -> dict:
    bench.client.call("images.prepare", {"image": bench.service.options.image}, timeout=1200)
    return root(bench, prepared=True)


CHECKS = {check.__name__: check for check in (entry, messages, crowd, methods, removal, root, prepared_root)}


def main() -> int:
    options = block_check.read_options()
    folder = options.work / "rights-check"
    shutil.rmtree(folder, ignore_errors=True)
    bench = Bench(options, folder)
    return service_runs.report(folder, CHECKS, options, bench, bench.service)


if __name__ == "__main__":
    sys.exit(main())
