# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The views `take_pictures.py` knows: a scene of `scenes*.js` and what is done in it first."""

from __future__ import annotations

from playwright.sync_api import Page


def steps(*parts):
    """`button:Name`, `radio:Name`, `menu:Name`, `tab:Name`, `switch:Name`, or a function; one after the other."""
    def run(page: Page) -> None:
        for part in parts:
            if callable(part):
                part(page)
                continue
            kind, name = part.split(":", 1)
            if kind == "tab":
                page.locator("nav").get_by_role("button", name=name).click()
            else:
                page.get_by_role("menuitem" if kind == "menu" else kind, name=name, exact=kind != "radio").first.click()
    return run


def open_list(page: Page) -> None:
    page.get_by_role("dialog").locator("select").first.click()


def options(page: Page) -> None:
    page.get_by_role("button", name="More options").click()


def last_card(page: Page) -> None:
    page.get_by_role("button", name="More").nth(3).click()


def by_keyboard(page: Page) -> None:
    for _ in range(9):
        page.keyboard.press("Tab")


def scrolled(page: Page) -> None:
    page.wait_for_timeout(200)
    page.evaluate("document.querySelectorAll('.lx-scroll').forEach(e => e.scrollTop = 1e5)")


def broken_text(page: Page) -> None:
    field = page.get_by_role("dialog").locator("textarea")
    field.fill(field.input_value().replace('"dpi": 320,', '"dpi": 320'))


def had_many(page: Page) -> None:
    """The list had eight devices when the program was closed."""
    page.evaluate("localStorage.setItem('lx.devices-count', '8')")
    page.reload()
    page.wait_for_timeout(600)


def token_named(page: Page) -> None:
    page.get_by_role("dialog").locator("input").first.fill("laptop")
    page.get_by_role("button", name="Add", exact=True).click()


def downloading(page: Page) -> None:
    page.get_by_role("button", name="Download").click()
    page.wait_for_timeout(200)
    page.evaluate("""() => window.__emit('pull-progress',
      { item: 'runtime@0.2.14', kind: 'runtime', stage: 'download', percent: 62, bytes: 74e6, total: 120e6 })""")


def notices(page: Page) -> None:
    page.evaluate("""() => { const id = window.__scene.window.slice(7);
      window.__emit('device-notice', { id, message: '`gpu` was reset; the picture comes back by itself' });
      window.__emit('device-notice', { id, message: 'Screenshot saved', tone: 'info' }); }""")


def typed(text: str):
    """Fills the first text field of the dialog."""
    return lambda page: page.get_by_role("dialog").locator("textarea, input[placeholder^='host']").first.fill(text)


def row_menu(index: int, item: str):
    def run(page: Page) -> None:
        page.get_by_role("list", name="Proxies").get_by_role("button", name="More").nth(index).click()
        page.get_by_role("menuitem", name=item).click()
    return run


def pick(page: Page) -> None:
    page.get_by_role("dialog").get_by_role("button", name="Proxy: ").click()


def choose(name: str):
    return lambda page: (pick(page), page.get_by_role("option", name=name).first.click())


def zones(*typed: str):
    """The list of time zones of the open dialog, narrowed; with a second text, the choice of that one."""
    def run(page: Page) -> None:
        page.get_by_role("dialog").get_by_role("button", name="Time zone: ").click()
        page.wait_for_timeout(700)
        if typed:
            page.get_by_role("combobox", name="Search city", exact=False).fill(typed[0])
        if len(typed) > 1:
            page.get_by_role("option", name=typed[1]).click()
    return run


def search(text: str):
    return lambda page: page.get_by_placeholder("Search", exact=False).first.fill(text)


def found(index: int):
    """What the check of one proxy of the list found."""
    return lambda page: page.get_by_role("list", name="Proxies").get_by_role("listitem").nth(index).locator("[aria-haspopup=dialog]").click()


def own_service(page: Page) -> None:
    page.get_by_role("menuitem", name="Own address").click()
    page.get_by_placeholder("https://ip.example.com/").fill("ip.example.com/me")
    page.get_by_role("button", name="Use it").click()


def chosen(*indexes: int):
    """Several devices, chosen by their boxes."""
    def run(page: Page) -> None:
        for index in indexes:
            page.locator("article").nth(index).hover()
            page.locator("article").nth(index).get_by_role("checkbox").check()
    return run


def bar(action: str):
    return lambda page: page.get_by_role("toolbar").get_by_role("button", name=action, exact=False).first.click()


def slowly(page: Page) -> None:
    page.evaluate("window.__slow = 1500")


NEW = "button:New device"
PROXIES = "tab:Proxies"
VIA = "button:Check via: Automatic"
LINES = "# my provider\nsocks5://customer:pa55@192.0.2.10:1080\n192.0.2.11:1080:customer:pa55\nhttps://192.0.2.12:443\n203.0.113.1:1080\n192.0.2.13"
SETTINGS = steps("button:More", "menu:Settings")


def settings_of(section: str, *more):
    return steps(SETTINGS, f"radio:{section}", *more)


VIEWS = {
    "devices": ("states", None), "devices-empty": ("empty", None), "devices-one": ("one", None), "devices-five": ("five", None), "devices-one-on": ("one_running", None),
    "devices-many": ("many", None), "devices-many-end": ("many", scrolled), "devices-hover": ("states", lambda page: page.locator("article").nth(3).hover()),
    "devices-menu": ("states", steps("button:More")), "devices-loading": ("loading", None), "devices-loading-many": ("loading", had_many), "devices-no-service": ("no_service", None), "devices-not-ready": ("not_ready", None), "fault": ("fault", None),
    "devices-search": ("many", search("android 17 gpu")), "devices-running": ("many", steps("radio:Running")), "devices-nothing": ("many", search("Atlantis")),
    "devices-select": ("many", chosen(0, 2)), "devices-select-more": ("many", chosen(3, 4, 5)), "devices-select-six": ("states", chosen(3, 4)),
    "devices-select-all": ("many", steps(chosen(0), "button:Select all 12")), "devices-delete-several": ("many", steps(chosen(3, 4), bar("Delete"))),
    "devices-starting-several": ("many_starts", steps(chosen(3, 4, 5), slowly, bar("Start"))), "devices-started-several": ("many_starts", steps(chosen(3, 4, 5), bar("Start"))),
    "create": ("states", steps(NEW)), "create-testing": ("states", steps(NEW, "radio:Testing")), "create-options": ("states", steps(NEW, "radio:Testing", options, scrolled)),
    "create-refused": ("states", steps(NEW, "button:Create device")), "create-mobile": ("states", steps(NEW, "radio:Tablet", "radio:Mobile")),
    "create-list": ("many", steps(NEW, open_list)), "create-google": ("full", steps(NEW)),
    "delete": ("states", steps(last_card, "menu:Delete")), "rename": ("states", steps(last_card, "menu:Rename")), "keyboard": ("states", by_keyboard),
    "message": ("full", steps("button:Sleep")),
    "device-hardware": ("full", SETTINGS), "device-hardware-end": ("full", steps(SETTINGS, scrolled)), "device-graphics": ("full", settings_of("Graphics")),
    "device-network": ("full", settings_of("Network")), "device-look": ("full", settings_of("Look")), "device-power": ("full", settings_of("Power")),
    "device-advanced": ("full", settings_of("Advanced")), "device-advanced-broken": ("full", settings_of("Advanced", broken_text)),
    "device-snapshots": ("full", steps("button:More", "menu:Snapshots…")), "device-snapshot-load": ("full", steps("button:More", "menu:Snapshots…", "button:Load")),
    "device-diagnosis": ("full", steps("button:More", "menu:Diagnostic file…")), "device-diagnosis-made": ("full", steps("button:More", "menu:Diagnostic file…", "button:Make the file")),
    "images": ("full", steps("tab:Images")), "images-end": ("full", steps("tab:Images", scrolled)), "images-none": ("no_images", steps("tab:Images")), "images-import": ("full", steps("tab:Images", "button:Import image")),
    "images-importing": ("importing", steps("tab:Images", "button:Import image", "menu:Import file…")), "images-base": ("full", steps("tab:Images", "button:Import image", "menu:Import file…")),
    "images-recipe": ("full", steps("tab:Images", "button:Open recipe…")), "images-recipe-broken": ("broken_recipe", steps("tab:Images", "button:Open recipe…")),
    "images-recipe-building": ("full", steps("tab:Images", "button:Open recipe…", "button:Build")),
    "settings": ("full", steps("tab:Settings")), "settings-end": ("full", steps("tab:Settings", scrolled)), "settings-off": ("access_off", steps("tab:Settings")),
    "settings-folder": ("full", steps("tab:Settings", lambda page: page.get_by_role("switch", name="Share the clipboard").click(), lambda page: page.get_by_role("textbox", name="Images folder").fill("D:\\Images\\Android"))),
    "settings-broken": ("access_broken", steps("tab:Settings")), "settings-not-ready": ("not_ready_settings", steps("tab:Settings")),
    "settings-access": ("access_off", steps("tab:Settings", "button:Switch on…", "radio:My network")), "settings-access-change": ("full", steps("tab:Settings", "button:Change…")),
    "settings-token": ("full", steps("tab:Settings", "button:Add token…")), "settings-token-made": ("full", steps("tab:Settings", "button:Add token…", token_named)),
    "settings-switch-off": ("full", steps("tab:Settings", "button:Switch off")),
    "first-run": ("first_run", None), "first-run-downloading": ("downloading", downloading), "first-run-unreachable": ("unreachable", None),
    "hypervisor": ("hypervisor", None), "hypervisor-bios": ("virtualization", None), "hypervisor-restart": ("restart", None), "vc-runtime": ("vc_runtime", None),
    "proxies": ("proxies", steps(PROXIES)), "proxies-end": ("proxies", steps(PROXIES, scrolled)), "proxies-none": ("proxies_none", steps(PROXIES)), "proxies-one": ("proxies_one", steps(PROXIES)),
    "proxies-many": ("proxies_thousand", steps(PROXIES)), "proxies-many-end": ("proxies_thousand", steps(PROXIES, scrolled)), "proxies-menu": ("proxies", steps(PROXIES, lambda page: page.get_by_role("list", name="Proxies").get_by_role("button", name="More").nth(1).click())),
    "proxies-search": ("proxies", steps(PROXIES, search("germany"))), "proxies-nothing": ("proxies", steps(PROXIES, search("Atlantis"))), "proxies-checking": ("proxies_checking", steps(PROXIES, "button:Check all")),
    "proxies-add": ("proxies", steps(PROXIES, "button:Add proxies")), "proxies-add-one": ("proxies", steps(PROXIES, "button:Add proxies", typed("192.0.2.10:1080:customer:pa55"))),
    "proxies-added": ("proxies", steps(PROXIES, "button:Add proxies", typed(LINES), "button:Add 5 proxies")), "proxies-edit": ("proxies", steps(PROXIES, row_menu(1, "Edit"))),
    "proxies-edit-live": ("proxies", steps(PROXIES, row_menu(0, "Edit"), lambda page: page.get_by_label("Port").fill("1081"))), "proxies-use": ("proxies", steps(PROXIES, row_menu(0, "Use on devices"))),
    "proxies-edit-sealed": ("proxies", steps(PROXIES, row_menu(5, "Edit"))), "proxies-added-all": ("proxies", steps(PROXIES, "button:Add proxies", typed("192.0.2.10:1080\n192.0.2.11:1080"), "button:Add 2 proxies")),
    "proxies-home": ("proxies", steps(PROXIES, "radio:Home-like")), "proxies-failed": ("proxies", steps(PROXIES, "radio:Not working")), "proxies-none-home": ("proxies", steps(PROXIES, search("japan"), "radio:Home-like")),
    "proxies-via": ("proxies", steps(PROXIES, VIA)), "proxies-via-own": ("proxies", steps(PROXIES, VIA, "menu:Own address…")), "proxies-via-kept": ("proxies", steps(PROXIES, VIA, own_service)),
    "proxies-found": ("proxies", steps(PROXIES, found(0))), "proxies-found-out": ("proxies", steps(PROXIES, found(2))), "proxies-found-failed": ("proxies", steps(PROXIES, found(3))),
    "proxies-add-home": ("proxies", steps(PROXIES, "button:Add proxies", typed("socks5://customer:pa55@192.0.2.10:1080"), "button:Check")),
    "proxies-add-other": ("proxies", steps(PROXIES, "button:Add proxies", typed("192.0.2.10:1080:customer:pa55"), "button:Check")),
    "proxies-add-failed": ("proxies", steps(PROXIES, "button:Add proxies", typed("192.0.2.66:1080:customer:pa55"), "button:Check")),
    "proxies-delete": ("proxies", steps(PROXIES, row_menu(1, "Delete"))), "proxies-delete-on": ("proxies", steps(PROXIES, row_menu(0, "Delete"))), "proxies-devices": ("proxies", None),
    "proxies-refused": ("proxies_refused", steps("button:Start")),
    "create-proxy-direct": ("proxies", steps(NEW)), "create-proxy": ("proxies", steps(NEW, choose("Netherlands 2"))), "create-proxy-list": ("proxies", steps(NEW, pick)), "create-proxy-many": ("proxies_thousand", steps(NEW, pick)),
    "create-proxy-tcp": ("proxies", steps(NEW, choose("203.0.113.3:8080"))), "create-proxy-failed": ("proxies", steps(NEW, choose("Backup"))), "create-proxy-none": ("proxies_none", steps(NEW, pick)),
    "create-proxy-add": ("proxies", steps(NEW, pick, "button:Add a proxy…", typed("192.0.2.10:1080:customer:pa55"))), "create-proxy-added": ("proxies", steps(NEW, pick, "button:Add a proxy…", typed("socks5://192.0.2.10:1080"), "button:Add and check")),
    "create-zones": ("proxies", steps(NEW, zones())), "create-zones-found": ("proxies", steps(NEW, zones("united st"))), "create-zone": ("proxies", steps(NEW, choose("Berlin"), zones("tokyo", "Asia/Tokyo"))),
    "create-proxy-mobile": ("proxies", steps(NEW, "radio:Mobile", choose("Berlin"))), "create-proxy-unchecked": ("proxies", steps(NEW, choose("Spare"))),
    "device-zone": ("proxies_listed", steps(settings_of("Network"), zones("kiev", "Europe/Kyiv"))), "device-proxy-own": ("proxies_own", settings_of("Network")), "device-proxy": ("proxies_listed", settings_of("Network")), "device-proxy-advanced": ("proxies_listed", settings_of("Advanced")),
    "window-booting": ("window_booting", None), "window-running": ("window_running", None), "window-busy": ("window_busy", None), "window-notices": ("window_running", notices),
    "window-sound": ("window_running", steps("button:Sound")), "window-camera": ("window_busy", lambda page: page.get_by_role("button", name="amera").first.click()),
    "window-keys": ("window_running", steps("button:Key map")), "window-keymap": ("window_running", steps("button:Key map", "button:Edit", lambda page: page.get_by_text("W A S D").click())),
    "window-menu": ("window_running", steps("button:Phone 1")), "window-stream": ("window_running", lambda page: page.get_by_role("button", name="tream").first.click()),
}
