# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Writes `THIRD-PARTY-NOTICES.txt`: the third-party code inside `luzd`, `luzctl`, `luzvm` and the Manager.

Rust: the normal (not dev, not build) dependencies of the four programs for Windows, from `cargo metadata --locked`,
with the licence files of the crate sources. The Manager's interface: the production packages of its
`package-lock.json` and the build tools that leave code in the bundle. The policy is `deny.toml`; a component without
a usable licence ends the run. `build_installer.py` calls it; by hand (after `npm ci` in `apps/manager`):

    python tools/release/third_party_notices.py --output THIRD-PARTY-NOTICES.txt
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from notice_licences import (  # noqa: E402
    NPM_EXTRA, REPO, TEXTS, Component, Policy, component, copyright_lines, licence_files, read_text,
)

TARGET = "x86_64-pc-windows-msvc"
# The Cargo workspaces with the names of their shipped programs (None: the workspace's root package).
WORKSPACES = {"vmm": ("luzd", "luzctl", "luzvm"), "apps/manager/src-tauri": None}
# Development packages of the Manager whose code the built interface carries (styles, loader and runtime helpers).
BUNDLED_BUILD_TOOLS = ("tailwindcss", "vite", "rolldown")
# Production packages that hold type declarations only.
TYPES_ONLY = ("@types/", "csstype")
# Crates with third-party data compiled in.
SERVICES = REPO / "vmm" / "crates" / "services"
RULE = "-" * 100


def cargo_metadata(workspace: Path) -> dict:
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET]
    done = subprocess.run(command, cwd=workspace, check=True, capture_output=True)
    return json.loads(done.stdout.decode("utf-8"))


def shipped_crates(metadata: dict, programs: tuple[str, ...] | None) -> list[dict]:
    """Packages from a registry that the programs reach over normal dependencies."""
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    if programs:
        waiting = [key for key, package in packages.items() if package["name"] in programs and not package["source"]]
        if len(waiting) != len(programs):
            raise SystemExit(f"not every program of {', '.join(programs)} is in the Cargo metadata")
    else:
        waiting = [metadata["resolve"]["root"]]
    seen: set[str] = set()
    while waiting:
        key = waiting.pop()
        if key in seen:
            continue
        seen.add(key)
        waiting += [dep["pkg"] for dep in nodes[key]["deps"] if any(k["kind"] is None for k in dep["dep_kinds"])]
    return [packages[key] for key in seen if packages[key]["source"]]


def rust_components(crates: list[dict], policy: Policy) -> list[Component]:
    unique = {(crate["name"], crate["version"]): crate for crate in crates}
    # MPL-2.0 has no copy in the repository: a crate that ships none borrows the text from one that does.
    donors: dict[str, str] = {}
    for _, crate in sorted(unique.items()):
        if crate["license"] != "MPL-2.0":
            continue
        for path in licence_files(Path(crate["manifest_path"]).parent)[0]:
            text = read_text(path)
            if text.startswith("Mozilla Public License Version 2.0"):
                donors.setdefault("MPL-2.0", text)
    return [
        component(
            name, version, crate["license"], Path(crate["manifest_path"]).parent,
            f"https://crates.io/crates/{name}/{version}", policy.for_crate(name),
            ", ".join(crate.get("authors") or []), crate.get("license_file"), donors,
        )
        for (name, version), crate in sorted(unique.items())
    ]


def npm_components(manager: Path, policy: Policy) -> list[Component]:
    lock = json.loads((manager / "package-lock.json").read_text(encoding="utf-8"))["packages"]
    found = []
    for key, entry in sorted(lock.items()):
        name = key.rpartition("node_modules/")[2]
        tool = key == f"node_modules/{name}" and name in BUNDLED_BUILD_TOOLS
        if not key or name.startswith(TYPES_ONLY) or (entry.get("dev") and not tool):
            continue
        folder = manager / key
        if not (folder / "package.json").is_file():
            if entry.get("optional"):
                continue
            raise SystemExit(f"{name} is not in node_modules: run `npm ci` in {manager.name}")
        manifest = json.loads((folder / "package.json").read_text(encoding="utf-8"))
        author = manifest.get("author") or ""
        author = author.get("name", "") if isinstance(author, dict) else author
        one = component(
            name, manifest["version"], manifest.get("license"), folder,
            entry.get("resolved") or f"https://www.npmjs.com/package/{name}/v/{manifest['version']}",
            policy.allowed | NPM_EXTRA, author,
        )
        # Vite's own file goes on with the licences of what runs inside the build tool, not in its output.
        one.texts = [text.split("\n# Licenses of bundled dependencies")[0].rstrip() for text in one.texts]
        one.copyright = copyright_lines(one.texts) or one.copyright
        found.append(one)
    return found


def other_components(crates: list[Component], rust_version: str) -> list[Component]:
    """Code inside the programs that is no package of its own."""
    mit = read_text(REPO / "LICENSES" / "MIT.txt")
    others = [Component(
        "Rust standard library", rust_version, "MIT OR Apache-2.0", ["Copyright (c) The Rust Project contributors"],
        [mit.replace("<year> <copyright holders>", "The Rust Project contributors")],
        f"https://github.com/rust-lang/rust/tree/{rust_version}",
    ), Component(
        "Operator catalog mcc-mnc-list (changed)", "97bc1652", "MIT", ["Copyright (c) 2016 Peter Bakondy"],
        [read_text(SERVICES / "luz-signals/data/NOTICE.operators")], "https://github.com/pbakondy/mcc-mnc-list",
    ), Component(
        "Cuttlefish modem simulator: SIM profile and AT dialect (changed)", "2026-12-01", "Apache-2.0",
        ["Copyright (C) The Android Open Source Project"],
        [read_text(SERVICES / "luz-hal-host/data/NOTICE.cuttlefish"), read_text(REPO / "LICENSES" / "Apache-2.0.txt")],
        "https://android.googlesource.com/device/google/cuttlefish",
    ), Component(
        "NSIS (the installer's own program)", "3.13", "Zlib AND bzip2-1.0.6 AND CPL-1.0",
        ["Copyright (C) 1999-2026 Contributors"], [read_text(TEXTS / "NSIS.txt")], "https://nsis.sourceforge.io",
    ), Component(
        "nsis_tauri_utils", "0.6.1", "MIT OR Apache-2.0", ["Copyright (c) 2019 - 2022 Tauri Programme within The Commons Conservancy"],
        [mit.replace("<year> <copyright holders>", "2019 - 2022 Tauri Programme within The Commons Conservancy")],
        "https://github.com/tauri-apps/nsis-tauri-utils",
    ), Component(
        "Country flags: Twemoji in the font of country-flag-emoji-polyfill", "0.1.10", "MIT AND CC-BY-4.0",
        ["Copyright (c) TalkJS", "Pictures: Copyright Twitter, Inc and other contributors, under CC-BY 4.0"],
        [mit.replace("<year> <copyright holders>", "TalkJS"), read_text(REPO / "LICENSES" / "CC-BY-4.0.txt")],
        "https://github.com/talkjs/country-flag-emoji-polyfill, https://github.com/twitter/twemoji",
    )]
    for crate in crates:
        if crate.name == "webview2-com-sys":
            others.append(Component(
                "Microsoft Edge WebView2 Loader", f"as in webview2-com-sys {crate.version}", "BSD-3-Clause",
                ["Copyright (C) Microsoft Corporation. All rights reserved."], [read_text(TEXTS / "WebView2.txt")],
                "https://www.nuget.org/packages/Microsoft.Web.WebView2",
            ))
    return others


def heading(components: list[Component]) -> list[str]:
    lines = [
        "THIRD-PARTY NOTICES", "",
        "Third-party software inside the programs of Luzarix Emulator for Windows: luzd, luzctl, luzvm and the",
        "Emulator Manager. The list follows the dependencies the programs are built from, so it may name a package",
        "whose code did not end up in a program. Where a package offers a choice of licences (OR), any of them",
        "applies. The runtime pack and the Android images carry their own notices.", "",
        "Components are used unchanged unless their name says otherwise; the source of each is at the address listed",
        "with it. The C code of AWS-LC (with its OpenSSL and ISC licensed parts) is inside the crate aws-lc-sys; the",
        "fonts Geist and Geist Mono (SIL Open Font License 1.1) are inside the @fontsource-variable packages.",
    ]
    copyleft = [one for one in components if "MPL-2.0" in one.licence]
    if copyleft:
        lines += ["", "Source code of the components under the Mozilla Public License 2.0 (not modified):"]
        lines += [f"  {one.name} {one.version}: {one.source}" for one in copyleft]
    return lines


def render(components: list[Component]) -> str:
    """The file: the components, then each distinct licence text once with the components that use it."""
    components = sorted(components, key=lambda one: (one.name.lower(), one.version))
    numbers: dict[str, int] = {}
    texts: list[tuple[str, list[str]]] = []
    lines = heading(components) + ["", RULE, f"COMPONENTS ({len(components)})", RULE]
    for one in components:
        used = []
        for text in one.texts:
            key = " ".join(text.split())
            if key not in numbers:
                numbers[key] = len(texts) + 1
                texts.append((text, []))
            number = numbers[key]
            label = f"{one.name} {one.version}"
            if label not in texts[number - 1][1]:
                texts[number - 1][1].append(label)
            used.append(number)
        lines += ["", f"{one.name} {one.version}", f"  Licence: {one.licence}"]
        lines += [f"  {line}" for line in one.copyright]
        lines += [f"  Source: {one.source}", f"  Texts: {', '.join(map(str, dict.fromkeys(used)))}"]
    lines += ["", RULE, f"LICENCE TEXTS ({len(texts)})", RULE]
    for number, (text, users) in enumerate(texts, 1):
        lines += ["", RULE, f"Text {number}. Used by: {', '.join(users)}", RULE, "", text]
    return "\n".join(lines) + "\n"


def collect(repo: Path = REPO) -> list[Component]:
    policy = Policy.read(repo / "deny.toml")
    crates = []
    for folder, programs in WORKSPACES.items():
        crates += shipped_crates(cargo_metadata(repo / folder), programs)
    rust = rust_components(crates, policy)
    rustc = subprocess.run(["rustc", "--version"], cwd=repo / "vmm", check=True, capture_output=True, text=True)
    return rust + other_components(rust, rustc.stdout.split()[1]) + npm_components(repo / "apps" / "manager", policy)


def summary(components: list[Component]) -> str:
    counts = Counter(one.licence for one in components)
    lines = [f"  {count:4}  {licence}" for licence, count in sorted(counts.items(), key=lambda i: (-i[1], i[0]))]
    return "\n".join([f"{len(components)} third-party components:", *lines])


def write(path: Path) -> Path:
    components = collect()
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(render(components).encode("utf-8"))
    print(summary(components))
    print(f"{path.name}: {path.stat().st_size} bytes")
    return path


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--output", type=Path, required=True)
    write(parser.parse_args(argv).output)


if __name__ == "__main__":
    main()
