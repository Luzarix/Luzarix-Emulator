# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds signal-probe.dex: javac against the Android platform's android.jar, then D8.

Inputs (downloads, checked): `<dev root>/downloads/android/android-37.0/android.jar` from
platform-37.0_r02.zip (SHA-1 ed8ebf7f8822a4de5686d427f237d2fa30ff7410, Google repository manifest) and
`<dev root>/tools/r8/r8-8.13.25.jar` (D8, Google Maven). Output: `signal-probe.dex` in OUT_DIR
(default: <dev root>/scratch/signal-probe), the path printed.
Usage: python build_probe.py [OUT_DIR]
"""

import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
ANDROID_JAR = dev_path("downloads", "android", "android-37.0", "android.jar")
D8 = dev_path("tools", "r8", "r8-8.13.25.jar")


def build(out: Path) -> Path:
    classes = out / "classes"
    shutil.rmtree(classes, ignore_errors=True)
    classes.mkdir(parents=True)
    subprocess.run(["javac", "--release", "17", "-cp", str(ANDROID_JAR), "-d", str(classes),
                    str(HERE / "SignalProbe.java")], check=True)
    dex_dir = out / "dex"
    shutil.rmtree(dex_dir, ignore_errors=True)
    dex_dir.mkdir()
    class_files = [str(p) for p in classes.rglob("*.class")]
    subprocess.run(["java", "-cp", str(D8), "com.android.tools.r8.D8", "--release", "--min-api", "34",
                    "--lib", str(ANDROID_JAR), "--output", str(dex_dir), *class_files], check=True)
    target = out / "signal-probe.dex"
    shutil.copyfile(dex_dir / "classes.dex", target)
    return target


if __name__ == "__main__":
    print(build(Path(sys.argv[1]) if len(sys.argv) > 1 else dev_path("scratch", "signal-probe")))
