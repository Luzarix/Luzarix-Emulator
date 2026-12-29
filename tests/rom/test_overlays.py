# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Resource overlays of the image: every one is described, enabled as intended, and the time comes from the computer."""

from __future__ import annotations

import sys
import xml.etree.ElementTree as ElementTree
import zipfile
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "rom" / "packages" / "luzarix-overlays"), str(ROOT / "rom" / "pipeline")]

import build_overlays  # noqa: E402
import target_names  # noqa: E402
from luzrom import rro  # noqa: E402

ANDROID = "{http://schemas.android.com/apk/res/android}"
FOLDERS = sorted(path.parent for path in build_overlays.HERE.glob("*/AndroidManifest.xml"))
# Overlays for some devices only: the boot property `luzvm` writes for them.
PER_DEVICE = {"no-lock-screen": ("lockscreen", "none"), "screen-kept-on": ("screen", "kept_on")}


def overlay(folder: Path) -> dict[str, str]:
    root = ElementTree.parse(folder / "AndroidManifest.xml").getroot()
    return {name.removeprefix(ANDROID): value for name, value in root.find("overlay").attrib.items()}


def test_every_overlay_is_static_and_described() -> None:
    packages = [ElementTree.parse(folder / "AndroidManifest.xml").getroot().get("package") for folder in FOLDERS]
    assert len(FOLDERS) == 13 and len(set(packages)) == len(packages)
    for folder in FOLDERS:
        assert overlay(folder)["isStatic"] == "true"
        assert f"| `{folder.name}` → `{build_overlays.apk_name(folder)}` |" in build_overlays.__doc__


def test_an_overlay_is_for_every_device_unless_a_boot_property_says_otherwise() -> None:
    assembly = ROOT / "vmm" / "crates" / "service" / "luz-device" / "src" / "assemble.rs"
    written = assembly.read_text(encoding="utf-8")
    for folder in FOLDERS:
        entry = overlay(folder)
        condition = (entry.get("requiredSystemPropertyName"), entry.get("requiredSystemPropertyValue"))
        if folder.name not in PER_DEVICE:
            assert condition == (None, None), folder.name
            continue
        name, value = PER_DEVICE[folder.name]
        assert condition == (f"ro.boot.luzarix.{name}", value)
        assert f"androidboot.luzarix.{name}" in written


def test_overlays_of_one_package_have_an_order() -> None:
    places = [(entry["targetPackage"], entry["priority"]) for entry in map(overlay, FOLDERS)]
    assert len(set(places)) == len(places)


def test_automatic_time_comes_from_the_computer_first() -> None:
    folder = build_overlays.HERE / "time-from-host"
    assert overlay(folder)["targetPackage"] == "android"
    values = ElementTree.parse(folder / "res" / "values" / "config.xml").getroot()
    [sources] = values.findall("string-array")
    assert sources.get("name") == "config_autoTimeSourcesPriority"
    # The agent speaks as `external`; Android's own sources stay for a device whose agent does not answer.
    assert [item.text for item in sources] == ["external", "network", "telephony"]
    assert "suggest_external_time" in (ROOT / "rom/packages/luzarix-agent/agentd/src/clock.rs").read_text(encoding="utf-8")


def test_every_phone_starts_with_the_grid_the_home_screen_is_made_for() -> None:
    grids = ElementTree.parse(build_overlays.HERE / "home-screen" / "res" / "xml" / "device_profiles.xml").getroot()
    launcher = "{http://schemas.android.com/apk/prv/res/com.android.launcher3}"
    first = {}
    for grid in grids:
        if any(option.get(f"{launcher}canBeDefault") == "true" for option in grid.iter("display-option")):
            devices = grid.get(f"{launcher}deviceCategory").split("|")
            if grid.get(f"{launcher}isFixedLandscape") != "true":
                first |= {device: (grid.get(f"{launcher}numColumns"), grid.get(f"{launcher}numHotseatIcons")) for device in devices}
    assert first["phone"] == ("4", "4") and first["tablet"] == ("6", "6")


def test_an_overlay_names_only_resources_whose_numbers_are_known() -> None:
    with_numbers = [folder for folder in FOLDERS if target_names.read(folder)]
    assert [folder.name for folder in with_numbers] == ["home-screen"]
    for folder in FOLDERS:
        target = target_names.read(folder)
        package = overlay(folder)["targetPackage"]
        assert target_names.used(folder, package) == (set(target.names) if target else set())
        assert target is None or target.package == package


def test_an_image_with_another_build_of_the_target_is_refused(tmp_path) -> None:
    apk = tmp_path / "Launcher3QuickStep.apk"
    with zipfile.ZipFile(apk, "w") as archive:
        archive.writestr("resources.arsc", b"numbers")
    rro.check_target("system_ext/launcher", apk, target_names.table_of(apk))
    with pytest.raises(ValueError, match="another build of system_ext/launcher"):
        rro.check_target("system_ext/launcher", apk, "0" * 64)
