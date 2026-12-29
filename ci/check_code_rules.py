# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Checks the code rules of the luzvm workspace against `vmm/code-rules.toml`.

Rules: dependencies only go down the layers; device crates never depend on each other; only the
allowed crates pick a hypervisor backend; crates without unsafe rights forbid `unsafe_code`; files
stay under the line limit; names avoid the banned words.

Usage: python ci/check_code_rules.py   (exit code 1 when a rule is broken)
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

VMM = Path(__file__).resolve().parent.parent / "vmm"
HARNESS_DIRS = {"benches", "tests", "fuzz"}
FORBID_UNSAFE = "#![forbid(unsafe_code)]"
ITEM_NAME = re.compile(
    r"\b(?:fn|mod|struct|enum|trait|type|static|union|const(?!\s+fn\b))\s+([A-Za-z_][A-Za-z0-9_]*)"
)
CAMEL_WORD = re.compile(r"[A-Z]+(?![a-z])|[A-Z]?[a-z0-9]+")


def load_packages() -> list[dict]:
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--offline"],
        cwd=VMM, check=True, capture_output=True, text=True, encoding="utf-8",
    ).stdout
    return json.loads(out)["packages"]


def group_of(manifest: Path) -> str:
    parts = manifest.resolve().relative_to(VMM.resolve()).parts
    if parts[0] == "crates":
        return parts[1]
    if parts[0] == "bins":
        return "bins"
    if parts[0] in HARNESS_DIRS:
        return "harness"
    raise ValueError(f"package outside the known layout: {manifest}")


def check_dependencies(packages: list[dict], rules: dict) -> list[str]:
    groups = rules["groups"]
    group_by_name = {p["name"]: group_of(Path(p["manifest_path"])) for p in packages}
    backends = set(rules["backends"]["crates"])
    backend_users = set(rules["backends"]["dependents"])
    errors = []
    for package in packages:
        name, group = package["name"], group_by_name[package["name"]]
        for dep in package["dependencies"]:
            dep_group = group_by_name.get(dep["name"])
            if dep_group is None:
                continue
            if dep["name"] in backends and name not in backend_users and group != "harness":
                errors.append(f"{name}: depends on the hypervisor backend {dep['name']}")
            rank, dep_rank = groups[group]["rank"], groups[dep_group]["rank"]
            same_group_allowed = dep_group == group and groups[group]["internal"]
            if dep_rank >= rank and not same_group_allowed:
                errors.append(f"{name} ({group}) -> {dep['name']} ({dep_group}): not down the layers")
    return errors


def crate_roots(package: dict) -> list[Path]:
    kinds = {"lib", "bin", "proc-macro", "rlib"}
    return [Path(t["src_path"]) for t in package["targets"] if kinds & set(t["kind"])]


def check_unsafe(packages: list[dict], rules: dict) -> list[str]:
    errors = []
    for package in packages:
        group = group_of(Path(package["manifest_path"]))
        if rules["groups"][group]["unsafe"]:
            continue
        for root in crate_roots(package):
            if FORBID_UNSAFE not in root.read_text(encoding="utf-8"):
                errors.append(f"{root.relative_to(VMM)}: missing {FORBID_UNSAFE}")
    return errors


def source_files() -> list[Path]:
    skipped = {"target", "artifacts", "corpus", "coverage"}
    return [p for p in VMM.rglob("*.rs") if not skipped & set(p.relative_to(VMM).parts)]


def check_sizes(files: list[Path], rules: dict) -> list[str]:
    limit = rules["size"]["max_file_lines"]
    exceptions = set(rules["size"]["exceptions"])
    errors = []
    for path in files:
        rel = path.relative_to(VMM).as_posix()
        lines = path.read_text(encoding="utf-8").count("\n")
        if lines > limit and rel not in exceptions:
            errors.append(f"{rel}: {lines} lines, limit {limit} — split the file")
    return errors


def words(name: str) -> list[str]:
    return [w.lower() for part in re.split(r"[_\-.]+", name) for w in CAMEL_WORD.findall(part)]


def banned_in(name: str, banned: set[str]) -> set[str]:
    return set(words(name)) & banned


def strip_comments_and_strings(text: str) -> str:
    text = re.sub(r"//[^\n]*", "", text)
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r'"(?:\\.|[^"\\])*"', '""', text)


def check_names(packages: list[dict], files: list[Path], rules: dict) -> list[str]:
    banned = set(rules["names"]["banned"])
    errors = []
    for package in packages:
        if hit := banned_in(package["name"], banned):
            errors.append(f"crate {package['name']}: banned word {sorted(hit)}")
    for path in files:
        rel = path.relative_to(VMM).as_posix()
        if hit := banned_in(path.stem, banned):
            errors.append(f"{rel}: file name has banned word {sorted(hit)}")
        code = strip_comments_and_strings(path.read_text(encoding="utf-8"))
        for match in ITEM_NAME.finditer(code):
            item = match.group(1)
            if item != "new" and (hit := banned_in(item, banned)):
                errors.append(f"{rel}: item `{item}` has banned word {sorted(hit)}")
    return errors


def main() -> int:
    rules = tomllib.loads((VMM / "code-rules.toml").read_text(encoding="utf-8"))
    packages = load_packages()
    files = source_files()
    errors = (
        check_dependencies(packages, rules)
        + check_unsafe(packages, rules)
        + check_sizes(files, rules)
        + check_names(packages, files, rules)
    )
    for error in errors:
        print(f"code rule: {error}")
    print(f"code rules: {len(packages)} packages, {len(files)} files, {len(errors)} problems")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
