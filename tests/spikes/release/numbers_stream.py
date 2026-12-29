# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Streams of `release_numbers.py`: latency and processor time of the service for each codec this computer encodes, at one
bitrate, to a MediaMTX of its own on this computer."""

from __future__ import annotations

import statistics
import subprocess
import threading
import time

from block_check import HIDDEN
from numbers_costs import HostMeter
from numbers_parts import SETTINGS, rest
from numbers_pictures import swipes

BITRATE_KBPS, FPS = 4000, 30
SERVER = """logLevel: info
api: no
metrics: no
pprof: no
playback: no
rtsp: no
rtmp: no
hls: no
srt: no
webrtc: yes
webrtcAddress: 127.0.0.1:{http}
webrtcLocalUDPAddress: 127.0.0.1:{media}
webrtcLocalTCPAddress: ''
webrtcIPsFromInterfaces: no
webrtcAdditionalHosts: [127.0.0.1]
paths:
  all_others:
"""


class Server:
    """MediaMTX, on the loopback address only."""

    def __init__(self, bench):
        folder, self.port = bench.work / "mediamtx", bench.options.media_port
        folder.mkdir(exist_ok=True)
        (folder / "server.yml").write_text(SERVER.format(http=self.port, media=self.port + 1), encoding="utf-8")
        self.log = open(folder / "server.log", "w", encoding="utf-8")
        self.process = subprocess.Popen([str(bench.options.mediamtx), "server.yml"], cwd=folder, stdout=self.log,
                                        stderr=subprocess.STDOUT, creationflags=HIDDEN)
        time.sleep(2)
        if self.process.poll() is not None:
            raise RuntimeError(f"MediaMTX ended: {(folder / 'server.log').read_text(encoding='utf-8')[-400:]}")

    def __enter__(self) -> Server:
        return self

    def __exit__(self, *_) -> None:
        self.process.kill()
        self.process.wait(10)
        self.log.close()


def wait_live(client, stream: str, limit: float = 60) -> dict:
    """The event of this stream: the end of the one before it may still be waiting to be read."""
    ends = time.time() + limit
    while time.time() < ends:
        name, seen = client.next_event(0.5) or ("", {})
        if name == "stream.state" and seen["id"] == stream and seen["state"] in ("live", "ended"):
            if seen["state"] == "ended":
                raise RuntimeError(f"the stream ended: {seen.get('reason')} {seen.get('error')}")
            return seen
    raise TimeoutError(f"the stream was not live in {limit:.0f} s")


def while_scrolling(bench, device, info: dict, each: float = 2.0) -> tuple[dict, list[tuple[float, dict]]]:
    """Processors while Settings scrolls, and what `stream.list` says meanwhile, with the time."""
    rounds = max(2, int(bench.waits.stream / 1.6))
    moving = threading.Thread(target=swipes, args=(device, rounds), daemon=True)
    moving.start()
    time.sleep(2)
    meter, listed = HostMeter(bench, info), []
    while moving.is_alive():
        time.sleep(each)
        listed += [(time.monotonic(), stream) for stream in bench.call("stream.list")["streams"]]
    return meter.read(), listed


def streamed(bench, device, info: dict, server: Server, codec: str) -> dict:
    began = time.time()
    stream = bench.call("stream.start", device=info["id"], url=f"http://127.0.0.1:{server.port}/{codec}/whip", codec=codec,
                        fps=FPS, bitrate_kbps=BITRATE_KBPS)
    live = wait_live(bench.client, stream["id"])
    after = round(time.time() - began, 2)
    used, listed = while_scrolling(bench, device, info)
    bench.call("stream.stop", stream=stream["id"])
    if len(listed) < 2:
        raise RuntimeError(f"stream.list had {len(listed)} answers while the picture moved")
    windows = [stream["latency"] for _, stream in listed if stream.get("latency")]
    sent, seconds = listed[-1][1]["frames"] - listed[0][1]["frames"], listed[-1][0] - listed[0][0]
    return {"live_after_s": after, "encoder": [live.get("encoder"), live.get("codec"), live.get("source")], "host": used,
            "service_percent_of_one_core": round(100 * used["by_program"].get("luzd", 0.0), 2),
            "frames_per_second": round(sent / seconds, 1),
            "latency_p50_ms": round(statistics.median(w["p50_us"] for w in windows) / 1000, 2) if windows else None,
            "latency_p95_ms": round(max(w["p95_us"] for w in windows) / 1000, 2) if windows else None}


def stream(bench) -> None:
    device, info = bench.running()
    encoders = bench.call("host.check", refresh=False).get("encoders") or []
    codecs = list(dict.fromkeys(["h264", *(encoder["codec"] for encoder in encoders)]))
    bench.note("encoders", encoders)
    rest(bench, info, bench.waits.settled)
    device.shell(SETTINGS)
    time.sleep(3)
    used, _ = while_scrolling(bench, device, info)
    bench.note("without_a_stream", {"host": used, "service_percent_of_one_core": round(100 * used["by_program"].get("luzd", 0.0), 2)})
    with Server(bench) as server:
        for codec in codecs:
            bench.note(codec, streamed(bench, device, info, server, codec))
            time.sleep(3)
