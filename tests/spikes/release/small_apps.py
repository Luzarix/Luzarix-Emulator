# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Apps without code for `image_check.py`, signed with a key made for the run (the tools of `build_overlays.py`)."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "rom" / "packages" / "luzarix-overlays"))
import build_overlays as tools  # noqa: E402

MANIFEST = """<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{package}">
    <uses-permission android:name="{permission}" />
    <application android:label="{label}" android:hasCode="false" />
</manifest>
"""
# Only an app of the system may have it, and only with `privileged`.
PERMISSION = "android.permission.READ_PRIVILEGED_PHONE_STATE"


def key(folder: Path) -> tuple[Path, Path]:
    private, certificate = folder / "key.pem", folder / "certificate.pem"
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-subj", "/CN=check",
                    "-keyout", str(private), "-out", str(certificate)], capture_output=True, check=True)
    return private, certificate


def build(folder: Path, names: list[str]) -> dict[str, Path]:
    """One APK per name, package `org.luzarix.check.<name>`."""
    work = folder / "work"
    work.mkdir(parents=True)
    private, certificate = key(work)
    classes = tools.signer(work)
    separator = ";" if sys.platform == "win32" else ":"
    apps = {}
    for name in names:
        manifest, unsigned, apps[name] = work / f"{name}.xml", work / f"{name}.unsigned.apk", folder / f"{name}.apk"
        manifest.write_text(MANIFEST.format(package=f"org.luzarix.check.{name}", label=f"Check {name}",
                                            permission=PERMISSION), encoding="utf-8")
        tools.run(tools.AAPT2, "link", "-o", unsigned, "-I", tools.ANDROID_JAR, "--manifest", manifest,
                  "--min-sdk-version", "30", "--target-sdk-version", tools.SDK, "--version-code", "1",
                  "--version-name", "1.0")
        tools.run("java", "-cp", f"{tools.APKSIG}{separator}{classes}", "ApkSign", private, certificate, unsigned,
                  apps[name], "30")
    return apps
