# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The apps of a device (`rom/packages/luzarix-look`): `/product/app/<package>/<package>.apk`, so that none takes the
folder of one of AOSP's.

An `optional` app of the set is in the image, but a new device does not have it: Android reads a rule for each
(`/product/etc/sysconfig/luzarix-app-<choice>.xml`, "preinstalled packages") when it makes the first user. For an app its
owner picked, `luzarix-agentd apps` lays an empty file over the rule before that, and keeps later changes
(`/product/etc/luzarix/apps.json` tells it the packages). The image says what can be picked: feature `app_<choice>`.
"""

from __future__ import annotations

import json
from pathlib import Path

from luzrom import overlay

PRODUCT_DIR = "app"
CATALOG = "apps.json"
CHOICES = "etc/luzarix/apps.json"
RULE = """<?xml version="1.0" encoding="utf-8"?>
<config>
    <install-in-user-type package="{package}">
        <do-not-install-in user-type="SYSTEM" />
        <do-not-install-in user-type="FULL" />
        <do-not-install-in user-type="PROFILE" />
    </install-in-user-type>
</config>
"""


def catalog(folder: Path) -> list[dict]:
    """The apps of a built set (`build_look.py`); checks that every APK is there."""
    apps = json.loads((folder / CATALOG).read_text(encoding="utf-8"))["apps"]
    missing = [app["name"] for app in apps if not (folder / f"{app['name']}.apk").is_file()]
    if missing or not apps:
        raise ValueError(f"app set {folder}: incomplete (missing {missing[:3]})")
    return apps


def choices(apps: list[dict]) -> dict[str, str]:
    """What the owner of a device can pick: the word of the configuration and the package."""
    return {app["name"].lower(): app["package"] for app in apps if app.get("optional")}


def features(apps: list[dict]) -> list[str]:
    return [f"app_{choice}" for choice in sorted(choices(apps))]


def add(tree: Path, folder: Path) -> list[str]:
    """Copies the apps into a product partition tree, with the rules of the optional ones; returns the added paths."""
    apps = catalog(folder)
    added = [] if (tree / PRODUCT_DIR).is_dir() else [overlay.add_dir(tree, PRODUCT_DIR)]
    for app in sorted(apps, key=lambda app: app["name"]):
        place = f"{PRODUCT_DIR}/{app['package']}"
        added.append(overlay.add_dir(tree, place))
        added.append(overlay.add_file(folder / f"{app['name']}.apk", tree, f"{place}/{app['package']}.apk"))
    picked = choices(apps)
    files = {f"etc/sysconfig/luzarix-app-{choice}.xml": RULE.format(package=package) for choice, package in picked.items()}
    files[CHOICES] = json.dumps(picked, indent=2, sort_keys=True) + "\n"
    for path, text in sorted(files.items()):
        added.append(overlay.add_text(text, tree, path))
    return added
