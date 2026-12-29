# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The downloads of a first run against a release served on this computer (ADR 0028), on an empty data folder.

    python tests/spikes/release/download_check.py --programs FOLDER --assets FOLDER --work FOLDER
        [--only no_release,runtime] [--boot] [--keep]

ASSETS is what `tools/release/make_assets.py catalog --rehearsal` left. Starts its own `luzd` with its own data folder
and endpoint, no setting besides the address and the rehearsal's key: what a user has after the installer. Checks what
is said without a release, that bad signatures, broken files and packs larger than the disk are refused, installs the
runtime pack and the image through a cancel and a server that goes away, and with `--boot` starts a device from them.
Prints the report, also written to `WORK/download-check/report.json`; exit code 1 when a check failed. `--keep` leaves
the installed folders, for `block_check.py`. No window opens; nothing leaves this computer.
"""

from __future__ import annotations

import argparse
import json
import shutil
import sys
import time
import traceback
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from download_runs import FirstRun, Pull, refusal  # noqa: E402
from release_server import ReleaseServer, asset_signing, differing_files, pack_larger_than_the_disk  # noqa: E402

NO_SERVER = "http://127.0.0.1:9/releases"
SLOW = 60e6
DEVICE = "Download check"
LEAST_FREE_GIB = 10


def no_release(run: FirstRun) -> dict:
    """What is said before there is a release, and without a network."""
    def catalog() -> None:
        run.client.catalog_list(refresh=True)

    run.download_from(f"{run.server.source}/none-yet", run.key)
    missing, shown = refusal(catalog), run.luzctl("runtime", "pull")
    run.download_from(NO_SERVER, run.key)
    unreachable = refusal(catalog)
    run.download_from(run.server.source, run.key)
    return {"missing": missing, "luzctl": shown, "unreachable": unreachable, "expect": {
        "a missing release is said": missing["kind"] == "download" and "nothing is published" in missing["message"],
        "luzctl names the address": "/latest/download/catalog.json" in shown and "nothing is published" in shown,
        "no network is said": unreachable["kind"] == "download" and "cannot be reached" in unreachable["message"],
        "the service names what is missing": run.problems() == {"runtime_pack", "images_folder"}}}


def signatures(run: FirstRun) -> dict:
    """A foreign key, a changed catalog and a changed manifest: nothing of them is used."""
    run.download_from(run.server.source, asset_signing.rehearsal_signer().public_line)
    other_key = refusal(lambda: run.client.catalog_list(refresh=True))
    run.download_from(run.server.source, run.key)
    catalog = (run.server.assets / "catalog.json").read_bytes()
    run.server.other_bytes = {"catalog.json": catalog + b"\n"}
    changed = refusal(lambda: run.client.catalog_list(refresh=True))
    item = json.loads(catalog)["items"][0]
    name = item["manifest"]
    run.server.other_bytes = {name: (run.server.assets / name).read_bytes() + b"\n"}
    run.client.catalog_list(refresh=True)
    manifest = Pull(run, item).done().said()
    run.server.other_bytes = {}
    return {"other_key": other_key, "changed_catalog": changed, "changed_manifest": manifest, "expect": {
        "each is refused as a download": {r.get("kind") for r in (other_key, changed, manifest)} == {"download"},
        "each names the signature": all("signature" in r.get("message", "") for r in (other_key, changed, manifest)),
        "the manifest is named": name in (manifest.get("detail") or "")}}


def room(run: FirstRun) -> dict:
    """A pack larger than the disk is refused before its download."""
    assets, key = pack_larger_than_the_disk(run.root / "large")
    server = ReleaseServer(assets)
    run.download_from(server.source, key)
    try:
        said = Pull(run, run.item("image")).done().said()
    finally:
        run.download_from(run.server.source, run.key)
        server.stop()
    return {"said": said, "expect": {"refused for the disk": said.get("kind") == "resource",
                                     "says how much": "MB more on the disk" in said.get("message", ""),
                                     "nothing was downloaded": server.packs_sent() == 0}}


def runtime(run: FirstRun) -> dict:
    """A broken file is refused and named; the next pull takes the rest and installs the pack."""
    item = run.item("runtime")
    broken = next(p.name for p in sorted(run.server.assets.glob("runtime-*.gfxstream_backend.dll.zst")))
    data = bytearray((run.server.assets / broken).read_bytes())
    data[len(data) // 2] ^= 1
    run.server.other_bytes = {broken: bytes(data)}
    run.server.forget()
    refused = Pull(run, item).done().said()
    nothing = run.client.runtime_list()["runtimes"]
    run.server.other_bytes = {}
    pull = Pull(run, item).done()
    installed = Path((pull.result or {}).get("path", "none"))
    return {"refused": refused, "again": pull.said(), "bytes_whole": run.server.packs_sent(),
            "expect": {"the broken file is refused": refused.get("kind") == "download",
                       "and named": broken in (refused.get("detail") or ""), "nothing was installed": nothing == [],
                       "progress moves": pull.moved(), "only the rest was loaded":
                       run.server.packs_sent() == item["download_bytes"],
                       "every file is right": installed.is_dir() and differing_files(installed) == [],
                       "devices start with it": bool((pull.result or {}).get("in_use")),
                       "no longer missing": "runtime_pack" not in run.problems()}}


def image(run: FirstRun) -> dict:
    """The image through a cancel and a server that goes away and comes back."""
    item, server = run.item("image"), run.server
    whole = item["download_bytes"]
    server.forget()
    server.bytes_per_second = SLOW
    first = Pull(run, item)
    first.wait_for(whole // 6)
    run.client.pull_cancel(first.name)
    cancelled = first.done(60).said()
    listed = run.client.call("images.list")["images"]
    second = Pull(run, item)
    second.wait_for(whole // 3)
    server.stop()
    gone = second.done(90).said()
    server.bytes_per_second = None
    server.start()
    third = Pull(run, item).done()
    folder = run.root / "data" / "images" / item["id"]
    repeated = server.packs_sent() - whole
    resumed = [name for name, start in server.asked if start]
    return {"cancelled": cancelled, "gone": gone, "third": third.said(), "download_bytes": whole,
            "bytes_sent_twice": repeated, "expect": {
                "the cancel ends the pull": cancelled.get("kind") == "cancelled",
                "nothing was installed": listed == [], "a server that goes away is said": gone.get("kind") == "download",
                "both later pulls resumed": len(resumed) >= 2, "little was loaded twice": 0 <= repeated < whole // 10,
                "progress moves": third.moved(),
                "every file is right": (folder / "pack.json").is_file() and differing_files(folder) == [],
                "no staging folder is left": not list(folder.parent.glob(".pull-*")),
                "nothing is missing now": not run.problems()}}


def boot(run: FirstRun) -> dict:
    """A device from the installed pair, everything left at its default."""
    client, began = run.client, time.time()
    config = {"luz_config": "1.4", "profile": "testing", "image": {"id": run.item("image")["id"]}}
    device = client.call("devices.create", {"name": DEVICE, "config": config})["id"]
    try:
        client.call("devices.start", {"device": device}, timeout=600)
        while (state := client.call("devices.get", {"device": device}))["state"] not in ("running", "stopped"):
            if time.time() - began > 600:
                break
            time.sleep(1)
        seconds = round(time.time() - began, 1)
        client.call("devices.stop", {"device": device, "timeout_ms": 60000}, timeout=120)
        stopped = client.call("devices.get", {"device": device})["state"]
    finally:
        for method in ("devices.kill", "devices.delete"):
            refusal(lambda: client.call(method, {"device": device}))
    return {"state": state["state"], "error": state.get("error"), "boot_s": seconds, "expect": {
        "the device runs": state["state"] == "running", "and stops": stopped == "stopped"}}


CHECKS = {check.__name__: check for check in (no_release, signatures, room, runtime, image)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in ("--programs", "--assets", "--work"):
        parser.add_argument(name, type=Path, required=True)
    parser.add_argument("--only", type=lambda text: text.split(","), default=list(CHECKS))
    parser.add_argument("--boot", action="store_true")
    parser.add_argument("--keep", action="store_true")
    options = parser.parse_args()
    if shutil.disk_usage(options.work.anchor).free < LEAST_FREE_GIB << 30:
        parser.error(f"less than {LEAST_FREE_GIB} GiB free")
    shutil.rmtree(root := options.work / "download-check", ignore_errors=True)
    run = FirstRun(options, root)
    report: dict = {"started": time.strftime("%Y-%m-%d %H:%M"), "checks": {}}
    chosen = {name: check for name, check in CHECKS.items() if name in options.only}
    try:
        for name, check in {**chosen, **({"boot": boot} if options.boot else {})}.items():
            began = time.time()
            try:
                found = check(run)
                found["ok"] = all(found["expect"].values())
            except Exception as error:  # the next check still says something
                found = {"ok": False, "error": f"{type(error).__name__}: {error}", "at": traceback.format_exc()[-600:]}
            found["seconds"] = round(time.time() - began, 1)
            report["checks"][name] = found
            (root / "report.json").write_text(json.dumps(report, indent=1, ensure_ascii=False), encoding="utf-8")
    finally:
        run.end()
        if not options.keep:
            shutil.rmtree(root / "data", ignore_errors=True)
    print(json.dumps(report, indent=1, ensure_ascii=False))
    return int(not all(check["ok"] for check in report["checks"].values()))


if __name__ == "__main__":
    sys.exit(main())
