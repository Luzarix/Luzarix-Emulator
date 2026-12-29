# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The screen stream (ADR 0023), end to end: `luzd` streams a running device to a local MediaMTX over WHIP.

    python tests/spikes/a4-stream/stream_check.py --luzd PATH_TO_LUZD --mediamtx FOLDER [--image ID] [--graphics auto]
        [--codec h264|auto|hevc|av1] [--seconds 20] [--luzctl PATH_TO_LUZCTL] [--keep]

Runs `luzd` in a fresh data folder (as `tests/spikes/api/luzd_session.py`) and MediaMTX with its loopback-only config
(`luzarix-test.yml` in FOLDER: WHIP on 127.0.0.1:8889, RTSP on 127.0.0.1:8554). Then: a device boots, `stream.start`
(WHIP url `…/luzarix/whip`), events `connecting` → `live`, swipes on the device while ffmpeg records the path back from
RTSP, `stream.list` (frames; every 2 s on a second connection the latency of lea/1 1.7: a frame's publication in the
ring → its hand-over to WebRTC), `stream.stop` → `ended` with `stopped`; ffprobe counts the recorded frames. Report on
stdout (JSON): `live.codec` is what the server chose, `recording[0].codec_name` what it passed on. With `--luzctl` the stream is driven by `luzctl streams start|list|stop` (a second process stops it)
instead of the session's own calls.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "api"))
import luzd_session  # noqa: E402
from luzd_session import Session, kill_devices, start_luzd  # noqa: E402

NAME = "Stream check"
WHIP = "http://127.0.0.1:8889/luzarix/whip"
RTSP = "rtsp://127.0.0.1:8554/luzarix"


def wait_stream(cli: Session, state: str, timeout: float) -> dict:
    deadline = time.time() + timeout
    while time.time() < deadline:
        for event in list(cli.events):
            cli.events.remove(event)
            if event["method"] == "stream.state" and event["params"]["state"] in (state, "ended"):
                return event["params"]
        cli.events.append(cli._line())
    raise TimeoutError(f"no stream.state {state}")


def start_recording(path: Path, seconds: int) -> subprocess.Popen:
    """ffmpeg reading the path back from RTSP; MediaMTX answers 404 until the publisher's session is up, so it is
    started again while it exits at once."""
    for _ in range(20):
        record = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-rtsp_transport", "tcp", "-i", RTSP, "-c", "copy",
                                   "-t", str(seconds), "-y", str(path)])
        time.sleep(1.5)
        if record.poll() is None:
            return record
        time.sleep(0.5)
    raise TimeoutError("the stream never appeared on RTSP")


class CliStream:
    """`luzctl streams start` as a child process: its lines say when the stream is live, `streams stop` ends it."""

    def __init__(self, luzctl: Path, device: str, url: str, codec: str):
        self.luzctl = luzctl
        self.env = {**os.environ, "LUZD_ENDPOINT": luzd_session.ENDPOINT}
        self.process = subprocess.Popen([str(luzctl), "streams", "start", device, url, "--codec", codec],
                                        env=self.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        self.lines: list[str] = []
        threading.Thread(target=lambda: self.lines.extend(self.process.stdout), daemon=True).start()

    def wait_line(self, word: str, timeout: float) -> str:
        deadline = time.time() + timeout
        while time.time() < deadline:
            for line in self.lines:
                if f" {word}" in line:
                    return line
            time.sleep(0.1)
        raise TimeoutError(f"luzctl printed no `{word}` line: {self.lines}")

    def run(self, *args: str) -> str:
        done = subprocess.run([str(self.luzctl), *args], env=self.env, capture_output=True, text=True, timeout=60)
        return done.stdout.strip()


def sample_latency(stop: threading.Event, samples: list) -> None:
    """`stream.list` every 2 s on its own connection: the stream's latency over its last frames (lea/1 1.7)."""
    poll = Session("stream-check-latency/0.1", versions=["1.7"])
    while not stop.wait(2):
        samples.extend(s["latency"] for s in poll.call("stream.list")["streams"] if s.get("latency"))


def latency_summary(samples: list) -> dict | None:
    """Median of the windows' medians, the largest 95th percentile, µs."""
    if not samples:
        return None
    medians = sorted(s["p50_us"] for s in samples)
    return {"windows": len(samples), "p50_us_median": medians[len(medians) // 2],
            "p95_us_max": max(s["p95_us"] for s in samples), "last": samples[-1]}


def swipes(cli: Session, seconds: float) -> None:
    """Scrolls the launcher's app list so the screen changes."""
    end = time.time() + seconds
    while time.time() < end:
        for y0, y1 in ((1000, 300), (300, 1000)):
            events = [{"pointer": 0, "action": "down", "x": 360, "y": y0}]
            events += [{"pointer": 0, "action": "move", "x": 360, "y": y0 + (y1 - y0) * k // 8} for k in range(1, 9)]
            events.append({"pointer": 0, "action": "up", "x": 360, "y": y1})
            for event in events:
                cli.call("device.call", {"device": NAME, "method": "input.touch", "params": {"events": [event]}})
                time.sleep(0.02)
            time.sleep(0.5)


def run_with_luzctl(args, cli: Session, result: dict, recording: Path, started: float) -> int:
    """The stream through `luzctl streams start|list|stop`; the device is stopped and deleted at the end."""
    stream = CliStream(args.luzctl, NAME, WHIP, args.codec)
    result["connecting"] = stream.wait_line("connecting", 15)
    result["live_line"] = stream.wait_line("live", 30)
    result["live_after_s"] = round(time.time() - started, 2)
    stream_id = result["connecting"].split()[1]
    record = start_recording(recording, args.seconds)
    swipes(cli, args.seconds)
    record.wait(args.seconds + 30)
    result["list"] = stream.run("streams", "list").splitlines()
    result["json_list"] = json.loads(stream.run("--json", "streams", "list"))["streams"]
    result["stop"] = stream.run("streams", "stop", stream_id)
    result["exit_code"] = stream.process.wait(20)
    time.sleep(0.5)
    result["lines"] = stream.lines
    result["after_stop"] = stream.run("streams", "list").splitlines()
    probe = subprocess.run(["ffprobe", "-v", "error", "-count_frames", "-select_streams", "v:0", "-show_entries",
                            "stream=codec_name,profile,width,height,nb_read_frames", "-of", "json", str(recording)],
                           capture_output=True, text=True)
    result["recording"] = json.loads(probe.stdout or "{}").get("streams")
    cli.call("devices.stop", {"device": NAME, "force": True})
    cli.call("devices.delete", {"device": NAME, "force": True})
    cli.call("service.shutdown", {"stop_devices": True})
    return 0 if result["exit_code"] == 0 else 1


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--luzd", type=Path, required=True)
    parser.add_argument("--mediamtx", type=Path, required=True)
    parser.add_argument("--image", default=None)
    parser.add_argument("--graphics", default="auto")
    parser.add_argument("--codec", default="h264", choices=("h264", "auto", "hevc", "av1"))
    parser.add_argument("--luzctl", type=Path, default=None)
    parser.add_argument("--seconds", type=int, default=20)
    parser.add_argument("--keep", action="store_true")
    args = parser.parse_args()
    watchdog = threading.Timer(20 * 60, lambda: os._exit(3))
    watchdog.daemon = True
    watchdog.start()
    luzd_session.EVENTS.append("stream.state")
    root = Path(tempfile.mkdtemp(prefix="luzd-stream-"))
    recording = root / "stream.mkv"
    result: dict = {"data": str(root)}
    server = subprocess.Popen([str(args.mediamtx / "mediamtx.exe"), "luzarix-test.yml"], cwd=args.mediamtx,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    service = start_luzd(args.luzd, root)
    try:
        cli = Session("stream-check/0.1", versions=["1.9"])
        image = args.image or cli.call("images.list")["images"][-1]["id"]
        config = {"luz_config": "1.3", "profile": "testing", "image": {"id": image}, "display": {"keep_on": True},
                  "gpu": {"mode": args.graphics}}
        cli.call("devices.create", {"name": NAME, "config": config})
        cli.call("devices.start", {"device": NAME})
        cli.wait_state("running", 300)
        result["image"] = image
        result["graphics"] = cli.call("devices.get", {"device": NAME}).get("graphics", {}).get("mode")
        result["encoders"] = cli.call("host.check").get("encoders")
        started = time.time()
        if args.luzctl:
            return run_with_luzctl(args, cli, result, recording, started)
        stream = cli.call("stream.start", {"device": NAME, "url": WHIP, "codec": args.codec})
        live = wait_stream(cli, "live", 30)
        result["live_after_s"] = round(time.time() - started, 2)
        result["live"] = {k: live.get(k) for k in
                          ("state", "source", "codec", "encoder", "hardware", "reason", "error")}
        if live["state"] != "live":
            return 1
        record = start_recording(recording, args.seconds)
        sampling, samples = threading.Event(), []
        threading.Thread(target=sample_latency, args=(sampling, samples), daemon=True).start()
        swipes(cli, args.seconds)
        sampling.set()
        record.wait(args.seconds + 30)
        listed = cli.call("stream.list")["streams"]
        result["frames_sent"] = listed[0]["frames"] if listed else None
        result["latency"] = latency_summary(samples)
        result["power"] = cli.call("device.call", {"device": NAME, "method": "vm.status"}).get("power")
        cli.call("stream.stop", {"stream": stream["id"]})
        ended = wait_stream(cli, "ended", 15)
        result["ended"] = {k: ended.get(k) for k in ("state", "reason", "frames", "error")}
        probe = subprocess.run(["ffprobe", "-v", "error", "-count_frames", "-select_streams", "v:0", "-show_entries",
                                "stream=codec_name,profile,width,height,nb_read_frames", "-of", "json",
                                str(recording)], capture_output=True, text=True)
        result["recording"] = json.loads(probe.stdout or "{}").get("streams")
        cli.call("devices.stop", {"device": NAME, "force": True})
        cli.call("devices.delete", {"device": NAME, "force": True})
        cli.call("service.shutdown", {"stop_devices": True})
        service.wait(30)
    finally:
        print(json.dumps(result, indent=2), flush=True)
        for process in (service, server):
            if process.poll() is None:
                process.kill()
        kill_devices(root)
        if not args.keep:
            shutil.rmtree(root, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
