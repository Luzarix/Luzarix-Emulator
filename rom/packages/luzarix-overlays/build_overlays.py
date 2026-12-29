# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds the image's static resource overlays (aapt2, javac + apksig).

Each folder with an `AndroidManifest.xml` is one overlay. With a boot property it is enabled only on a device where that
matches (`requiredSystemPropertyName`, set per device through bootconfig):

| Overlay | Boot property | What it changes |
|---|---|---|
| `no-lock-screen` → `LuzarixNoLockScreen.apk` | `ro.boot.luzarix.lockscreen=none` | no keyguard from the first frame |
| `screen-kept-on` → `LuzarixScreenKeptOn.apk` | `ro.boot.luzarix.screen=kept_on` | neither the power key's short press nor laying the phone on its face turns the screen off; no fade to black |
| `bluetooth-off` → `LuzarixBluetoothOff.apk` | none: every device | Bluetooth is off until somebody turns it on |
| `time-from-host` → `LuzarixTimeFromHost.apk` | none: every device | automatic time comes from the computer first |
| `round-icons` → `LuzarixRoundIcons.apk` | none: every device | every app's icon is a circle |
| `dark-theme` → `LuzarixDarkTheme.apk` | none: every device | a new device starts with the dark theme |
| `gesture-navigation` → `LuzarixGestureNavigation.apk` | none: every device | gestures instead of the row of three buttons, until Settings say otherwise |
| `default-apps` → `LuzarixDefaultApps.apk` | none: every device | phone, messages, browser and gallery are those of `../luzarix-look/apps.json` |
| `call-screen` → `LuzarixCallScreen.apk` | none: every device | a call opens the screen of that phone app |
| `files-name` → `LuzarixFilesName.apk` | none: every device | the file manager is called Files |
| `music-name` → `LuzarixMusicName.apk` | none: every device | the music player is called Music |
| `recorder-name` → `LuzarixRecorderName.apk` | none: every device | the voice recorder is called Recorder |
| `home-screen` → `LuzarixHomeScreen.apk` | none: every device | the home screen of every phone has 4 by 4 icons; folders are a light glass |

Signed with the platform key pair `<dev root>/keys/luzarix/platform.*.pem` (the project's for official images); the
pipeline puts them in `/product/overlay` (`build_image.py --overlays`). An overlay with a `target.txt` names resources of one
build of its target (`target_names.py`); the pipeline refuses an image with another build.

Tools (pinned, SHA-1 of Google Maven checked): aapt2 9.5.3-16666295 (`<dev root>/tools/aapt2/aapt2.exe`),
apksig 9.5.3 (`<dev root>/tools/apksig/apksig-9.5.3.jar`); compile-only `android.jar` of platform 37.

Usage: python build_overlays.py [OUT_DIR]   (default <dev root>/build/luzarix-overlays)
"""

from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
import target_names  # noqa: E402
from devroot import dev_path  # noqa: E402

HERE = Path(__file__).resolve().parent
AAPT2 = dev_path("tools", "aapt2", "aapt2.exe")
APKSIG = dev_path("tools", "apksig", "apksig-9.5.3.jar")
ANDROID_JAR = dev_path("downloads", "android", "android-37.0", "android.jar")
KEY = dev_path("keys", "luzarix", "platform.pk8.pem")
CERTIFICATE = dev_path("keys", "luzarix", "platform.x509.pem")
OUT = dev_path("build", "luzarix-overlays")
SDK = "37"
CATALOG = "overlays.json"


def apk_name(folder: Path) -> str:
    """`no-lock-screen` → `LuzarixNoLockScreen.apk`."""
    return "Luzarix" + "".join(part.capitalize() for part in folder.name.split("-")) + ".apk"


def run(*args: str | Path) -> None:
    result = subprocess.run([str(arg) for arg in args], capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit(f"{Path(str(args[0])).name} failed: {(result.stderr or result.stdout).strip()[-1500:]}")


def signer(work: Path) -> Path:
    classes = work / "signer"
    classes.mkdir(parents=True, exist_ok=True)
    run("javac", "--release", "17", "-cp", APKSIG, "-d", classes, HERE / "signer" / "ApkSign.java")
    return classes


def build_one(folder: Path, work: Path, classes: Path, out: Path) -> Path:
    compiled = work / f"{folder.name}.flata"
    unsigned = work / f"{folder.name}.unsigned.apk"
    run(AAPT2, "compile", "--dir", folder / "res", "-o", compiled)
    named = target_names.read(folder)
    # A package number of its own: at run time Android takes every 0x7f in an overlay that is 0x7f itself for the overlay's.
    # Equal values stay apart: the target's own value for the night wins over one the overlay has for every configuration.
    beside = ["-I", target_names.stand_in(named, work / f"{folder.name}.target", AAPT2, ANDROID_JAR, run),
              "--package-id", "0x80", "--no-resource-deduping"] if named else []
    run(AAPT2, "link", "-o", unsigned, "-I", ANDROID_JAR, *beside, "--manifest", folder / "AndroidManifest.xml",
        "--min-sdk-version", SDK, "--target-sdk-version", SDK, "--version-code", "1", "--version-name", "1.0",
        compiled)
    target = out / apk_name(folder)
    sign(classes, unsigned, target)
    return target


def sign(classes: Path, unsigned: Path, target: Path) -> None:
    """Our signature on an APK; one it had is replaced."""
    run("java", "-cp", f"{APKSIG}{';' if sys.platform == 'win32' else ':'}{classes}", "ApkSign",
        KEY, CERTIFICATE, unsigned, target, SDK)


def build(out: Path) -> dict:
    work = out / "work"
    shutil.rmtree(out, ignore_errors=True)
    work.mkdir(parents=True)
    classes = signer(work)
    files, targets = {}, {}
    for folder in sorted(path.parent for path in HERE.glob("*/AndroidManifest.xml")):
        apk = build_one(folder, work, classes, out)
        files[apk.name] = hashlib.sha256(apk.read_bytes()).hexdigest()
        if named := target_names.read(folder):
            targets[named.file] = named.table
    shutil.rmtree(work)
    catalog = {"luz_overlays": 1, "files": files, "targets": targets}
    (out / CATALOG).write_text(json.dumps(catalog, indent=2) + "\n", encoding="utf-8")
    return catalog


def main() -> int:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else OUT
    catalog = build(out)
    print(f"{len(catalog['files'])} overlays: {', '.join(catalog['files'])} -> {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
