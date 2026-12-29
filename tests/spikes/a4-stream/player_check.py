# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""A browser plays the screen stream (ADR 0023): `luzd` streams a device to a local MediaMTX over WHIP, and the
MediaMTX WebRTC page (WHEP) plays it in a headless Chrome; the video element must show frames of the device's size.

    python tests/spikes/a4-stream/player_check.py --luzd PATH_TO_LUZD --mediamtx FOLDER --chrome PATH_TO_CHROME
        [--image ID] [--seconds 15]

Runs `luzd` in a fresh data folder (as `stream_check.py`), MediaMTX with its loopback-only config, and Chrome with
DevTools on a loopback port; reads `videoWidth`, `videoHeight`, the decoded frame count and `currentTime` of the page's
video twice, a few seconds apart, while the device's screen changes. Report on stdout (JSON).
"""

from __future__ import annotations

import argparse
import asyncio
import json
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "api"))
import luzd_session  # noqa: E402
from luzd_session import Session, kill_devices, start_luzd  # noqa: E402

NAME = "Player check"
PATH = "playercheck"
WHIP = f"http://127.0.0.1:8889/{PATH}/whip"
PLAYER = f"http://127.0.0.1:8889/{PATH}"
DEVTOOLS_PORT = 9555


async def cdp(websocket_url: str, method: str, params: dict) -> dict:
    import websockets  # noqa: PLC0415 (only this check needs it)

    async with websockets.connect(websocket_url, max_size=None) as ws:
        await ws.send(json.dumps({"id": 1, "method": method, "params": params}))
        while True:
            message = json.loads(await ws.recv())
            if message.get("id") == 1:
                return message.get("result", {})


async def video_state(websocket_url: str) -> dict:

    expression = """(() => { const v = document.querySelector('video'); if (!v) return null;
        const q = v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : {};
        return {width: v.videoWidth, height: v.videoHeight, time: v.currentTime, frames: q.totalVideoFrames ?? null,
                paused: v.paused}; })()"""
    result = await cdp(websocket_url, "Runtime.evaluate", {"expression": expression, "returnByValue": True})
    return result.get("result", {}).get("value")


def page_url() -> str:
    """The browser's tab (headless Chrome opens one blank tab; the player is opened in it with Page.navigate)."""
    for _ in range(20):
        try:
            targets = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{DEVTOOLS_PORT}/json", timeout=5).read())
        except OSError:
            targets = []
        for target in targets:
            if target.get("type") == "page":
                return target["webSocketDebuggerUrl"]
        time.sleep(0.5)
    raise RuntimeError("no browser tab")


def swipe(cli: Session) -> None:
    for y0, y1 in ((1000, 300), (300, 1000)):
        events = [{"pointer": 0, "action": "down", "x": 360, "y": y0}]
        events += [{"pointer": 0, "action": "move", "x": 360, "y": y0 + (y1 - y0) * k // 8} for k in range(1, 9)]
        events.append({"pointer": 0, "action": "up", "x": 360, "y": y1})
        for event in events:
            cli.call("device.call", {"device": NAME, "method": "input.touch", "params": {"events": [event]}})
            time.sleep(0.02)
        time.sleep(0.4)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--luzd", type=Path, required=True)
    parser.add_argument("--mediamtx", type=Path, required=True)
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--image")
    parser.add_argument("--seconds", type=float, default=15)
    args = parser.parse_args()
    root = Path(tempfile.mkdtemp(prefix="luzd-player-"))
    result: dict = {"data": str(root)}
    server = subprocess.Popen([str(args.mediamtx / "mediamtx.exe"), "luzarix-test.yml"], cwd=args.mediamtx,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    service = start_luzd(args.luzd, root)
    chrome = None
    try:
        cli = Session("player-check/0.1", versions=["1.7"])
        image = args.image or cli.call("images.list")["images"][-1]["id"]
        config = {"luz_config": "1.3", "profile": "testing", "image": {"id": image}, "display": {"keep_on": True}}
        cli.call("devices.create", {"name": NAME, "config": config})
        cli.call("devices.start", {"device": NAME})
        cli.wait_state("running", 300)
        stream = cli.call("stream.start", {"device": NAME, "url": WHIP})
        deadline = time.time() + 30
        while time.time() < deadline and cli.call("stream.list")["streams"][0]["state"] != "live":
            time.sleep(0.5)
        result["stream"] = {k: cli.call("stream.list")["streams"][0].get(k) for k in ("state", "source", "encoder")}
        chrome = subprocess.Popen([str(args.chrome), "--headless=new", f"--remote-debugging-port={DEVTOOLS_PORT}",
                                   f"--user-data-dir={root / 'chrome'}", "--no-first-run",
                                   "--autoplay-policy=no-user-gesture-required",
                                   "--disable-features=WebRtcHideLocalIpsWithMdns", "about:blank"],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        url = page_url()
        asyncio.run(cdp(url, "Page.navigate", {"url": PLAYER}))
        time.sleep(5)
        swipe(cli)
        first = asyncio.run(video_state(url))
        end = time.time() + args.seconds
        while time.time() < end:
            swipe(cli)
        second = asyncio.run(video_state(url))
        result["video"] = {"first": first, "second": second}
        result["ok"] = bool(first and second and second["width"] == 720 and second["height"] == 1280
                            and second["time"] > first["time"] and not second["paused"])
        cli.call("stream.stop", {"stream": stream["id"]})
        cli.call("devices.stop", {"device": NAME, "force": True})
        cli.call("devices.delete", {"device": NAME, "force": True})
        cli.call("service.shutdown", {"stop_devices": True})
        service.wait(30)
        return 0 if result["ok"] else 1
    finally:
        print(json.dumps(result, indent=2), flush=True)
        for process in (chrome, service, server):
            if process is not None and process.poll() is None:
                process.kill()
        kill_devices(root)


if __name__ == "__main__":
    sys.exit(main())
