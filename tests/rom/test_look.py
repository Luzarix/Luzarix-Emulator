# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The apps and the home screen of a device (rom/packages/luzarix-look, rom/pipeline/luzrom/app_set.py) and its closed ADB."""

import argparse
import hashlib
import itertools
import json
import re
import sys
import xml.etree.ElementTree as ElementTree
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
LOOK = REPO / "rom" / "packages" / "luzarix-look"
ETC = REPO / "rom" / "overlay" / "product" / "etc"
sys.path[:0] = [str(REPO / "rom" / "pipeline"), str(LOOK), str(REPO / "rom" / "kernel")]

import build_image  # noqa: E402
import build_look  # noqa: E402
import fetch_sources  # noqa: E402
import pack_manifest  # noqa: E402
from luzrom import app_set, cleanup, overlay  # noqa: E402

APPS = json.loads(build_look.SET.read_text(encoding="utf-8"))["apps"]
PACKAGES = {app["package"] for app in APPS}
WEBVIEW = REPO / "rom" / "packages" / "luzarix-webview" / "webview.json"


@pytest.fixture
def tree(tmp_path, monkeypatch):
    """A product partition; the pipeline runs as root on Linux, a test does not."""
    for name in ("chown", "chmod"):
        monkeypatch.setattr(overlay.os, name, lambda *_: None, raising=False)
    root = tmp_path / "product"
    for folder in ("etc/sysconfig", "etc/luzarix"):
        (root / folder).mkdir(parents=True)
    return root


def made(path: Path) -> Path:
    path.write_bytes(b"apk")
    return path


def built(folder: Path) -> Path:
    folder.mkdir()
    for app in (listed := [build_look.LOOK, *APPS]):
        (folder / f"{app['name']}.apk").write_bytes(b"apk")
    (folder / app_set.CATALOG).write_text(json.dumps({"apps": listed}), encoding="utf-8")
    return folder


def test_every_app_is_pinned_and_says_where_it_comes_from():
    assert len(PACKAGES) == len({app["name"] for app in APPS}) == len(APPS)
    for app in APPS:
        assert app["url"].startswith("https://") and re.search("/[0-9a-f]{40}$", app["source"]), app["name"]
        assert re.fullmatch("[0-9a-f]{64}", app["sha256"]) and re.fullmatch("[0-9a-f]{64}", build_look.pinned(app))
    # The browser is of the build the WebView is taken from: one download, one version to keep up with.
    pin = json.loads(WEBVIEW.read_text(encoding="utf-8"))["builds"]["x86_64"]
    [browser] = [app for app in APPS if app["name"] == "Chromium"]
    assert (browser["sha256"], browser["member_sha256"]) == (pin["archive_sha256"], pin["browser_sha256"])
    assert browser["url"].endswith(pin["object"]) and browser["source"].endswith(pin["git_revision"])


def test_only_the_browser_gets_our_signature(tmp_path, monkeypatch):
    """Its own is Chromium's test key, which is public; the others keep the signature of their authors."""
    signed = []
    monkeypatch.setattr(build_look.overlays, "signer", lambda work: work)
    monkeypatch.setattr(build_look.overlays, "build_one", lambda folder, work, classes, out: made(out / "own.apk"))
    monkeypatch.setattr(build_look.overlays, "sign", lambda classes, apk, out: signed.append(out.name) or made(out))
    monkeypatch.setattr(build_look, "fetch", lambda app, cache: made(tmp_path / "cache.apk"))
    build_look.build(tmp_path / "out", tmp_path)
    assert signed == ["Chromium.apk"]
    assert len(list((tmp_path / "out").glob("*.apk"))) == len(APPS) + 1


def test_a_download_that_is_not_the_pinned_file_is_refused(tmp_path):
    source = tmp_path / "app.apk"
    source.write_bytes(b"the app")
    app = {"name": "App", "version": "1", "url": source.as_uri(), "sha256": hashlib.sha256(b"the app").hexdigest()}
    assert build_look.fetch(app, tmp_path / "cache").read_bytes() == b"the app"
    source.write_bytes(b"another")
    assert build_look.fetch(app, tmp_path / "cache").read_bytes() == b"the app", "from the cache"
    with pytest.raises(SystemExit, match="not the pinned file"):
        build_look.fetch(app, tmp_path / "empty")
    assert not list((tmp_path / "empty").iterdir())


def test_optional_apps_are_in_the_image_and_not_on_a_new_device(tree, tmp_path):
    added = app_set.add(tree, built(tmp_path / "set"))
    assert "/app/org.fossify.phone/org.fossify.phone.apk" in added
    assert (tree / "app/org.fossify.clock/org.fossify.clock.apk").is_file()
    choices = json.loads((tree / app_set.CHOICES).read_text(encoding="utf-8"))
    assert choices["clock"] == "org.fossify.clock" and "phone" not in choices
    rules = {path.stem.removeprefix("luzarix-app-"): path for path in (tree / "etc/sysconfig").iterdir()}
    assert set(rules) == set(choices)
    for choice, path in rules.items():
        [rule] = ElementTree.parse(path).getroot()
        assert (rule.tag, rule.get("package")) == ("install-in-user-type", choices[choice])
        assert {(user.tag, user.get("user-type")) for user in rule} == {
            ("do-not-install-in", kind) for kind in ("SYSTEM", "FULL", "PROFILE")}
    assert app_set.features(APPS) == [f"app_{choice}" for choice in sorted(choices)]
    assert len(ElementTree.parse(ETC / "luzarix" / "app-picked.xml").getroot()) == 0


def test_every_part_of_the_command_line_gets_into_the_partition(tree, tmp_path, monkeypatch):
    """An image was once built without its apps: they were named in the report and nowhere else."""
    seen = {}
    for module, name in ((build_image.wallpaper, "wallpapers"), (build_image.rro, "overlays"), (build_image.apps, "apps"),
                         (build_image.app_set, "look")):
        monkeypatch.setattr(module, "add", lambda _, folder, name=name: seen.setdefault(name, folder) and [])
    for name in ("add_tree", "append_tree", "set_props"):
        monkeypatch.setattr(overlay, name, lambda *_: [])
    monkeypatch.setattr(build_image.sepolicy, "mapping_sha256", lambda *_: "")
    (tree / "etc" / "selinux").mkdir()
    (tree / "bin").mkdir()
    program = tmp_path / "program"
    program.write_bytes(b"")
    folders = {name: tmp_path / name for name in ("wallpapers", "overlays", "apps", "look")}
    args = argparse.Namespace(agent=program, ui_jar=None, guest_vulkan=None, digitalis=None, binfmt=None, **folders)
    monkeypatch.setattr(build_image.cleanup, "listed", lambda _: [])
    build_image.overlays(args, program, None, [])["product_a"](tree)
    assert seen == folders


def test_an_incomplete_set_is_refused(tmp_path):
    folder = built(tmp_path / "set")
    (folder / "Phone.apk").unlink()
    with pytest.raises(ValueError, match="Phone"):
        app_set.catalog(folder)


# The arrangements of the home screen and their columns: phones, tablets.
LAYOUTS = {"xml": 4, "xml-sw600dp": 6}
PLAY_STORE = "com.android.vending"


def layout(folder: str) -> ElementTree.Element:
    return ElementTree.parse(LOOK / "res" / folder / "partner_default_layout.xml").getroot()


def there(entry: ElementTree.Element, present: set[str]) -> bool:
    """Whether Launcher3 puts something in the place of `entry`: a folder with one app is that app, one with none is nothing;
    `resolve` takes its first app that is there."""
    if entry.tag in ("folder", "resolve"):
        return any(there(app, present) for app in entry)
    address = entry.get("uri", "")
    if "APP_MARKET" in address or address.startswith("market:"):
        return PLAY_STORE in present
    return entry.get("packageName") in present or "APP_BROWSER" in address


@pytest.mark.parametrize("folder", LAYOUTS)
def test_the_home_screen_is_even_whatever_apps_a_device_has(folder):
    columns, entries = LAYOUTS[folder], list(layout(folder))
    [clock] = [entry for entry in entries if entry.tag == "appwidget"]
    assert (clock.get("x"), clock.get("y"), clock.get("spanX")) == ("0", "0", str(columns))
    always = {app["package"] for app in APPS if not app["optional"]} | {"com.android.settings"}
    may_be = sorted(app["package"] for app in APPS if app["optional"]) + [PLAY_STORE]
    for picked in itertools.product((False, True), repeat=len(may_be)):
        present = always | set(itertools.compress(may_be, picked))
        places = [entry for entry in entries if entry is not clock and there(entry, present)]
        dock = sorted(int(entry.get("x")) for entry in places if entry.get("container") == "-101")
        row = sorted(int(entry.get("x")) for entry in places if entry.get("container") is None)
        assert dock == list(range(columns)), present
        assert {entry.get("y") for entry in places if entry.get("container") is None} == {"-1"}
        # No gap in it, and as much room on the left as on the right.
        assert row == list(range(row[0], columns - row[0])), present
        assert folder != "xml" or row == dock, "both rows of a phone are full"


@pytest.mark.parametrize("folder", LAYOUTS)
def test_the_home_screen_names_apps_of_the_image(folder):
    named = {entry.get("packageName"): entry.get("className") for entry in layout(folder).iter() if entry.get("packageName")}
    assert set(named) <= PACKAGES | {"com.android.settings", build_look.LOOK["package"]}
    # The icon on the home screen is the start page that is switched on (its colour).
    config = ElementTree.parse(ETC / "sysconfig" / "luzarix-look.xml").getroot()
    on = {rule.get("package"): rule.get("package") + part.get("class") for rule in config for part in rule
          if part.get("enabled") == "true"}
    assert {package: named[package] for package in on if package in named} == {
        package: page for package, page in on.items() if package in named}
    assert set(on) <= PACKAGES


def test_every_app_is_there_once():
    """AOSP's sample leaves where an app of the set takes its place."""
    removed = {entry.get("package") for entry in json.loads(cleanup.LIST.read_text(encoding="utf-8"))["remove"]}
    assert {f"com.android.{name}" for name in ("dialer", "messaging", "contacts", "gallery3d", "camera2", "deskclock",
                                               "calendar", "music")} <= removed
    assert not removed & PACKAGES


def test_the_licences_and_sources_of_the_apps_are_told():
    entries = pack_manifest.app_licenses({"look": [build_look.LOOK, *APPS]})
    assert len(entries) == len(APPS) and all(entry["sources_url"].startswith("https://") for entry in entries)
    archives = fetch_sources.of_apps(APPS)
    assert {archive["project"] for archive in archives} == {a["package"] for a in APPS if "GPL" in a["spdx"]}
    assert fetch_sources.url("", archives[0]).startswith("https://github.com/FossifyOrg/")


def test_adb_is_for_the_computer_only():
    rule = (ETC / "init" / "luzarix-adb.rc").read_text(encoding="utf-8")
    [address] = re.findall(r"^    setprop service\.adb\.listen_addrs (.+)$", rule, re.MULTILINE)
    assert address == "vsock:5555", "no TCP port in the device: every app could connect to it"
    assert "setprop persist.sys.usb.config none" in rule, "USB debugging is off"
    assert not re.search(r"^    (re)?start adbd$", rule, re.MULTILINE), "Android stops this one at the end of a boot"
    root = (ETC / "init" / "luzarix-root.rc").read_text(encoding="utf-8")
    [service] = re.findall(r"^service (\S+) /apex/com\.android\.adbd/bin/adbd ", rule, re.MULTILINE)
    assert f"    start {service}\n" in rule and f"    restart {service}\n" in root
    removed = {entry["path"] for entry in json.loads(cleanup.LIST.read_text(encoding="utf-8"))["remove"]}
    assert "etc/init/set_adb.rc" in removed, "it would switch USB debugging on after every boot"
    assert build_image.ADB_PROPS == {"ro.adb.secure": "1"}


def test_the_first_settings_are_there_before_android():
    rules = (ETC / "init" / "luzarix-agent.rc").read_text(encoding="utf-8")
    [action] = re.findall(r"^on post-fs-data\n((?:    .+\n)+)", rules, re.MULTILINE)
    folders, step = action.rsplit("\n", 2)[0], action.splitlines()[-1].strip()
    assert "mkdir /data/system/users/0 0700 system system" in folders, "the agent writes into it, with Android's rights"
    assert step == "exec_start luzarix-first-settings", "init waits for the end of it"
    assert "service luzarix-first-settings /product/bin/luzarix-agentd first-settings\n" in rules
