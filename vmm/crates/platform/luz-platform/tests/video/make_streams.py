# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Makes the video streams of the decoder tests again: `python make_streams.py` with ffmpeg on the PATH.

Each has 24 pictures of 320 x 180, one grey each: picture n has the luma 24 + 8 n. H.264 and HEVC use two B pictures, so
their pictures leave the decoder in another order than they go in. All are IVF files (a 32-byte header, then the
size, the time and the bytes of each access unit): ffmpeg writes that for VP9 and AV1, this script for the others.
"""

import json
import struct
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
PICTURES = "color=c=black:s=320x180:r=30:d=0.8,format=yuv420p,geq=lum='24+N*8':cb=128:cr=128"
COLOUR = ["-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"]
WITH_ORDER = {
    "avc": ("libx264", b"H264", ["-profile:v", "high", "-bf", "2", "-b_strategy", "0", "-qp", "20", "-x264-params", "aud=1"],
            "h264", b"\0\0\1\x09"),
    "hevc": ("libx265", b"HEVC", ["-x265-params", "bframes=2:b-adapt=0:qp=20:aud=1:info=0:log-level=none"],
             "hevc", b"\0\0\1\x46\1"),
}
IN_ORDER = {"vp9": ("libvpx-vp9", []), "av1": ("libaom-av1", ["-cpu-used", "6"])}


def ffmpeg(*args: str) -> None:
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *args], check=True)


def encode(encoder: str, options: list[str], target: Path) -> None:
    ffmpeg("-f", "lavfi", "-i", PICTURES, "-c:v", encoder, *options, *COLOUR, str(target))


def times(file: Path) -> list[int]:
    """The presentation times in the order of decoding, counted in pictures from 0."""
    shown = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "packet=pts_time", "-of", "json", str(file)],
                           check=True, capture_output=True, text=True).stdout
    found = [round(float(packet["pts_time"]) * 30) for packet in json.loads(shown)["packets"]]
    return [time - min(found) for time in found]


def main() -> None:
    for name, (encoder, options) in IN_ORDER.items():
        encode(encoder, ["-crf", "20", "-b:v", "0", *options], HERE / f"{name}.ivf")
    with tempfile.TemporaryDirectory() as folder:
        for name, (encoder, fourcc, options, raw, delimiter) in WITH_ORDER.items():
            film, stream = Path(folder) / f"{name}.mkv", Path(folder) / f"{name}.{raw}"
            encode(encoder, options, film)
            ffmpeg("-i", str(film), "-c", "copy", "-f", raw, str(stream))
            first, *units = stream.read_bytes().split(delimiter)
            units = [delimiter + unit for unit in units]
            order = times(film)
            # What comes before the first delimiter: parameter sets of the first unit, or that unit itself.
            units = [first + units[0], *units[1:]] if len(units) == len(order) else [first, *units]
            assert len(units) == len(order) == 24, (name, len(units), len(order))
            out = struct.pack("<4sHH4sHHIIII", b"DKIF", 0, 32, fourcc, 320, 180, 30, 1, len(units), 0)
            for time, unit in zip(order, units, strict=True):
                out += struct.pack("<IQ", len(unit), time) + unit
            (HERE / f"{name}.ivf").write_bytes(out)


if __name__ == "__main__":
    main()
