# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What `manager_check.py pages` looks at: no device is started."""

from __future__ import annotations

import json
import re
import time
from pathlib import Path

DIALOG = "[role=dialog]"
CHOSEN = """[...document.querySelectorAll('[role=dialog] [role=radio][aria-checked=true]')]
  .map(b => b.innerText.split('\\n')[0])"""
# What each profile puts into the create dialog: its memory and power mode. The number of cores follows the computer
# ("Automatic: N cores", ADR 0046), so only that it is offered as automatic is looked at.
PROFILES = {"Minimal": ("2 GB", "Eco"), "Automation": ("2 GB", "Balanced"),
            "Testing": ("4 GB", "Balanced"), "Performance": ("4 GB", "Performance")}


def seen(page, shots: Path, name: str, checks: dict, **expect) -> None:
    """One view: its picture, the texts that do not fit, and what was expected of it."""
    page.shot(shots / f"{name}.png")
    cut = page.cut_texts()
    checks[name] = {"expect": expect, "cut": cut, "ok": all(expect.values()) and not cut}


def create_dialog(page, shots: Path, checks: dict) -> None:
    # The profiles come a moment after the dialog; opened again when they did not.
    for _ in range(2):
        page.click("New device")
        time.sleep(2)
        if "Profile" in page.text(DIALOG):
            break
        page.click("Cancel", DIALOG)
    # Before anything is pressed: the profile the device will have, and whose time zone it takes.
    applied = {"standard_profile_chosen": any(name in page.eval(CHOSEN) for name in PROFILES),
               # Offered by a service that has the list of proxies (lea/1 1.9).
               "time_zone": "Time zone" in page.text(DIALOG) or page.invoke("proxies_list") is None}
    page.click("More options", DIALOG)
    for name, wanted in PROFILES.items():
        page.click(name, f"{DIALOG} [role=radiogroup]")
        chosen = [text.replace("\xa0", " ") for text in page.eval(CHOSEN)]
        memory, power = wanted
        said = page.text(DIALOG).replace("\xa0", " ")
        offered = f"Automatic: {memory}" in said and re.search(r"Automatic: \d+ cores", said) is not None
        # Processor and memory are left to the service; the graphics say "Automatic" too.
        applied[name] = offered and chosen.count("Automatic") == 3 and power in chosen
    seen(page, shots, "create", checks, **applied)
    page.click("Minimal", f"{DIALOG} [role=radiogroup]")
    before = len(page.invoke("overview")["devices"])
    page.click("Create device", DIALOG)
    ends = time.time() + 60
    while page.text(DIALOG) and time.time() < ends:
        time.sleep(1)
    listed = page.text("main").count("Start")
    seen(page, shots, "devices", checks, listed_once=listed == before + 1)


def settings_dialog(page, shots: Path, checks: dict) -> None:
    page.click("More")
    page.click("Settings", "[role=menu]")
    time.sleep(1)
    save = f"[...document.querySelectorAll('{DIALOG} button')].find(b => b.innerText.trim() === 'Save').disabled"
    for name in ("Hardware", "Graphics", "Network", "Look", "Power", "Advanced"):
        page.click(name, DIALOG)
        seen(page, shots, f"settings-{name.lower()}", checks, save_waits_for_a_change=page.eval(save))
    config = json.loads(page.eval(f"document.querySelector('{DIALOG} textarea').value"))
    config["no_such_member"] = 1
    page.eval("""(() => { const field = document.querySelector('[role=dialog] textarea');
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(field, %s);
      field.dispatchEvent(new Event('input', {bubbles: true})); })()""" % json.dumps(json.dumps(config, indent=2)))
    time.sleep(1)
    page.click("Save", DIALOG)
    time.sleep(2)
    seen(page, shots, "settings-refused", checks, names_the_member="no_such_member" in page.text(DIALOG))
    page.click("Cancel", DIALOG)


def proxies_page(page, shots: Path, checks: dict) -> None:
    """The list of proxies and its dialog. A service without the list (before lea/1 1.9) must have no tab for it."""
    tab = page.click("Proxies", "nav")
    if page.invoke("proxies_list") is None:
        checks["page-proxies"] = {"expect": {"no_tab": not tab}, "cut": [], "ok": not tab}
        return
    time.sleep(1)
    seen(page, shots, "page-proxies", checks, titled="Proxies" in page.text("main"))
    page.click("Add proxies", "main")
    time.sleep(1)
    add = f"[...document.querySelectorAll('{DIALOG} button')].find(b => b.innerText.trim() === 'Add proxy').disabled"
    seen(page, shots, "proxies-add", checks, waits_for_a_line=page.eval(add))
    page.click("Cancel", DIALOG)
    time.sleep(1)


def pages(page, shots: Path, checks: dict) -> None:
    page.click("Devices", "nav")
    create_dialog(page, shots, checks)
    settings_dialog(page, shots, checks)
    proxies_page(page, shots, checks)
    for name in ("Images", "Settings", "Devices"):
        page.click(name, "nav")
        time.sleep(1)
        seen(page, shots, f"page-{name.lower()}", checks, titled=name in page.text("main"))
