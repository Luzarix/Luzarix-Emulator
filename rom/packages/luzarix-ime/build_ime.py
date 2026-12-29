# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds LuzarixIme.apk, the board's input method (javac, D8, aapt2, apksig).

Sources: `AndroidManifest.xml`, `res/`, `src/com/luzarix/ime/*.java` (Apache-2.0). Text of any language reaches it
from luzarix-agent (`input.text`, abstract socket `@luzarix-ime`) and is committed into the focused field.

Tools as for `luzarix-overlays/build_overlays.py` and `luzarix-ui/build_ui.py` (pinned): aapt2 9.5.3, apksig 9.5.3,
D8 of r8 8.13.25, compile-only `android.jar` of platform 37. Signed with the key pair
`<dev root>/keys/luzarix/platform.*.pem` (the project's for official images, an own test pair otherwise; an app key
here, not the framework's platform key).

Writes `<OUT>/LuzarixIme.apk` and `<OUT>/apps.json` (`{"luz_apps": 1, "files": {name: sha256}}`); the image pipeline
puts every listed APK at `/product/priv-app/<name>/<name>.apk` (`build_image.py --apps`).
Usage: python build_ime.py [OUT_DIR]   (default <dev root>/build/luzarix-apps)
"""

from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
PACKAGES = HERE.parent
AAPT2 = dev_path("tools", "aapt2", "aapt2.exe")
APKSIG = dev_path("tools", "apksig", "apksig-9.5.3.jar")
D8 = dev_path("tools", "r8", "r8-8.13.25.jar")
ANDROID_JAR = dev_path("downloads", "android", "android-37.0", "android.jar")
KEY = dev_path("keys", "luzarix", "platform.pk8.pem")
CERTIFICATE = dev_path("keys", "luzarix", "platform.x509.pem")
OUT = dev_path("build", "luzarix-apps")
APK = "LuzarixIme.apk"
SDK = "37"
CATALOG = "apps.json"
ZIP_TIME = (2026, 1, 1, 0, 0, 0)


def run(*args: str | Path) -> None:
    result = subprocess.run([str(arg) for arg in args], capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit(f"{Path(str(args[0])).name} failed: {(result.stderr or result.stdout).strip()[-1500:]}")


def dex(work: Path) -> Path:
    classes, dex_dir = work / "classes", work / "dex"
    for folder in (classes, dex_dir):
        folder.mkdir(parents=True)
    sources = [str(p) for p in (HERE / "src").rglob("*.java")]
    run("javac", "--release", "17", "-cp", ANDROID_JAR, "-d", classes, *sources)
    class_files = [str(p) for p in classes.rglob("*.class")]
    run("java", "-cp", D8, "com.android.tools.r8.D8", "--release", "--min-api", "34", "--lib", ANDROID_JAR,
        "--output", dex_dir, *class_files)
    return dex_dir / "classes.dex"


def build(out: Path) -> dict:
    work = out / "work"
    shutil.rmtree(out, ignore_errors=True)
    work.mkdir(parents=True)
    compiled, unsigned = work / "res.flata", work / "unsigned.apk"
    run(AAPT2, "compile", "--dir", HERE / "res", "-o", compiled)
    run(AAPT2, "link", "-o", unsigned, "-I", ANDROID_JAR, "--manifest", HERE / "AndroidManifest.xml",
        "--min-sdk-version", SDK, "--target-sdk-version", SDK, "--version-code", "1", "--version-name", "1.0",
        compiled)
    with zipfile.ZipFile(unsigned, "a", zipfile.ZIP_DEFLATED) as archive:
        entry = zipfile.ZipInfo("classes.dex", ZIP_TIME)
        entry.compress_type = zipfile.ZIP_DEFLATED
        archive.writestr(entry, dex(work).read_bytes())
    signer = work / "signer"
    signer.mkdir()
    run("javac", "--release", "17", "-cp", APKSIG, "-d", signer, PACKAGES / "luzarix-overlays" / "signer" / "ApkSign.java")
    target = out / APK
    run("java", "-cp", f"{APKSIG}{';' if sys.platform == 'win32' else ':'}{signer}", "ApkSign",
        KEY, CERTIFICATE, unsigned, target, SDK)
    shutil.rmtree(work)
    catalog = {"luz_apps": 1, "files": {APK: hashlib.sha256(target.read_bytes()).hexdigest()}}
    (out / CATALOG).write_text(json.dumps(catalog, indent=2) + "\n", encoding="utf-8")
    return catalog


def main() -> int:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else OUT
    catalog = build(out)
    print(f"{', '.join(catalog['files'])} -> {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
