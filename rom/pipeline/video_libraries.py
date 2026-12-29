# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Copies the libraries of an image that its codec service is built against (`rom/packages/luzarix-video/build_video.sh`).

Usage: python3 video_libraries.py SUPER OUT_DIR   (WSL, root; SUPER raw or sparse)
"""

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from luzrom import video  # noqa: E402


def main() -> int:
    source, out = Path(sys.argv[1]), Path(sys.argv[2])
    with tempfile.TemporaryDirectory(dir="/var/tmp") as folder:
        work = Path(folder)
        subprocess.run([sys.executable, str(HERE / "lp_extract.py"), str(source), str(work), "system_a"], check=True)
        found = video.extract(work / "system_a.img", work)
        for name in ("inside", "outside"):
            shutil.copytree(found / name, out / name)
    print(f"{len(list((out / 'inside').iterdir()))} libraries in {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
