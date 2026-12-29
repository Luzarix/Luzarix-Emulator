# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds luzarix-ui.jar (the guest's UI-tree server, `src/luzarix/ui/UiServer.java`): javac against the
Android platform's android.jar, D8, then a jar holding `classes.dex` for `app_process`.

Inputs (downloads, checked by `tests/tools/signal-probe/build_probe.py`'s rules):
`<dev root>/downloads/android/android-37.0/android.jar` (platform-37.0_r02) and
`<dev root>/tools/r8/r8-8.13.25.jar` (D8). The image pipeline puts the jar at
`/product/framework/luzarix-ui.jar` (`build_image.py --ui-jar`).
Usage: python build_ui.py [OUT_DIR]   (default <dev root>/scratch/luzarix-ui; prints the jar path)
"""

import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
ANDROID_JAR = dev_path("downloads", "android", "android-37.0", "android.jar")
D8 = dev_path("tools", "r8", "r8-8.13.25.jar")
JAR_NAME = "luzarix-ui.jar"
# Fixed entry time: the same sources give the same jar (the image records its digest).
ZIP_TIME = (2026, 1, 1, 0, 0, 0)


def build(out: Path) -> Path:
    classes = out / "classes"
    shutil.rmtree(classes, ignore_errors=True)
    classes.mkdir(parents=True)
    sources = [str(p) for p in (HERE / "src").rglob("*.java")]
    subprocess.run(["javac", "--release", "17", "-cp", str(ANDROID_JAR), "-d", str(classes), *sources], check=True)
    dex_dir = out / "dex"
    shutil.rmtree(dex_dir, ignore_errors=True)
    dex_dir.mkdir()
    class_files = [str(p) for p in classes.rglob("*.class")]
    subprocess.run(["java", "-cp", str(D8), "com.android.tools.r8.D8", "--release", "--min-api", "34",
                    "--lib", str(ANDROID_JAR), "--output", str(dex_dir), *class_files], check=True)
    jar = out / JAR_NAME
    with zipfile.ZipFile(jar, "w", zipfile.ZIP_DEFLATED) as archive:
        entry = zipfile.ZipInfo("classes.dex", ZIP_TIME)
        entry.compress_type = zipfile.ZIP_DEFLATED
        archive.writestr(entry, (dex_dir / "classes.dex").read_bytes())
    return jar


if __name__ == "__main__":
    print(build(Path(sys.argv[1]) if len(sys.argv) > 1 else dev_path("scratch", "luzarix-ui")))
