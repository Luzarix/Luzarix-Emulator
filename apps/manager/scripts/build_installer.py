# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds the Manager's installer (NSIS) with the service's programs next to the Manager.

It builds `luzd`, `luzctl` and `luzvm` in release, stages them under the dev root (`staging/manager`), hands the
staged files and the third-party notices to `tauri build` as
bundle resources, then prints the size and SHA-256 of the installer and of what it staged. Everything is built in its
own Cargo output folder (`--target-dir`, default `<dev root>/cargo-target-dist`) with the folders of this computer
replaced in the programs; a last scan names the ones that are still there, and `--strict` turns that into a failure.
`--assets <folder>` puts what a release carries there: the installer, a zip of the service's programs and
`SHA256SUMS`. `--check-version [TAG]` only checks that the versions agree (and with the tag) and builds nothing.

    npm run app:build [-- --jobs 6 --target-dir <folder> --strict --assets <folder>]
    python scripts/build_installer.py --check-version v0.1.0
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shlex
import shutil
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

MANAGER = Path(__file__).resolve().parents[1]
REPO = MANAGER.parents[1]
sys.path[:0] = [str(REPO / "tools"), str(REPO / "tools" / "release")]
import third_party_notices  # noqa: E402
from computer_folders import cargo_home, local_folders, scan  # noqa: E402
from devroot import dev_path  # noqa: E402

SERVICES = ("luzd", "luzctl", "luzvm")
# Installed name of each licence file of the repository.
NOTICES = {"LICENSE": "LICENSE.txt", "NOTICE": "NOTICE.txt"}
# The licence texts of what the programs are built from, written by `tools/release/third_party_notices.py`.
THIRD_PARTY = "THIRD-PARTY-NOTICES.txt"


def versions(repo: Path = REPO) -> dict[str, str]:
    """The version each file of the repository states, by the file's path."""
    def toml(name: str) -> dict:
        return tomllib.loads((repo / name).read_text(encoding="utf-8"))

    def member(name: str) -> str:
        return json.loads((repo / name).read_text(encoding="utf-8"))["version"]

    return {
        "vmm/Cargo.toml": toml("vmm/Cargo.toml")["workspace"]["package"]["version"],
        "apps/manager/src-tauri/Cargo.toml": toml("apps/manager/src-tauri/Cargo.toml")["package"]["version"],
        "apps/manager/src-tauri/tauri.conf.json": member("apps/manager/src-tauri/tauri.conf.json"),
        "apps/manager/package.json": member("apps/manager/package.json"),
    }


def check_version(tag: str, repo: Path = REPO) -> str:
    """The one version of the repository; `tag`, when given, must be `v<version>`."""
    found = versions(repo)
    listed = ", ".join(f"{name} {version}" for name, version in found.items())
    if len(set(found.values())) != 1:
        raise SystemExit(f"the versions differ: {listed}")
    version = next(iter(found.values()))
    if tag and tag != f"v{version}":
        raise SystemExit(f"tag {tag} does not name version {version} (expected v{version}): {listed}")
    return version


def distribution_environment(target: Path) -> dict[str, str]:
    """Cargo's environment for programs that leave this computer: no folder of it inside, no PDB path."""
    home = cargo_home()
    folders = {REPO: "luzarix-emulator", home: "cargo", target: "target"}
    flags = [f"--remap-path-prefix={folder}={name}" for folder, name in folders.items()]
    flags.append("-Clink-arg=/PDBALTPATH:%_PDB%")
    # The encoded form keeps folder names with spaces whole.
    env = {**os.environ, "CARGO_TARGET_DIR": str(target), "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)}
    if os.name == "nt":
        # C libraries (aws-lc) keep `__FILE__`: MSVC cuts the user's folder off it. The folder above Cargo's home, as
        # some of the names come in the short form (`CARGO~1`).
        env["CFLAGS"] = shlex.quote(f"/d1trimfile:{home.parent}\\")
        env["CC_SHELL_ESCAPED_FLAGS"] = "1"
    return env


def stage_services(env: dict[str, str], jobs: int | None, staging: Path) -> list[Path]:
    command = ["cargo", "build", "--release", "--locked"]
    for name in SERVICES:
        command += ["-p", name]
    if jobs:
        command += ["-j", str(jobs)]
    subprocess.run(command, cwd=REPO / "vmm", env=env, check=True)
    shutil.rmtree(staging, ignore_errors=True)
    staging.mkdir(parents=True)
    built = Path(env["CARGO_TARGET_DIR"]) / "release"
    return [Path(shutil.copy2(built / f"{name}.exe", staging)) for name in SERVICES]


def build_bundle(env: dict[str, str], jobs: int | None, staged: list[Path], notices: Path, staging: Path) -> Path:
    """Runs `tauri build` with the staged files as resources; they land in the install folder itself."""
    resources = {str(path): path.name for path in (*staged, notices)}
    resources.update({str(REPO / source): name for source, name in NOTICES.items()})
    config = staging / "bundle.json"
    config.write_text(json.dumps({"bundle": {"resources": resources}}, indent=2), encoding="utf-8")
    bundles = Path(env["CARGO_TARGET_DIR"]) / "release" / "bundle" / "nsis"
    shutil.rmtree(bundles, ignore_errors=True)
    # `npm` alone finds the shell script of the same name, which Windows cannot run.
    npm = shutil.which("npm.cmd" if os.name == "nt" else "npm") or "npm"
    if jobs:
        env = {**env, "CARGO_BUILD_JOBS": str(jobs)}
    subprocess.run([npm, "run", "tauri", "--", "build", "--config", str(config)], cwd=MANAGER, env=env, check=True)
    installers = list(bundles.glob("*-setup.exe"))
    if len(installers) != 1:
        raise SystemExit(f"expected one installer in {bundles}, found {len(installers)}")
    return installers[0]


def require_empty(folder: Path) -> None:
    if folder.exists() and (not folder.is_dir() or any(folder.iterdir())):
        raise SystemExit(f"--assets must name a new or empty folder: {folder}")


def write_assets(installer: Path, services: list[Path], notices: Path, version: str, folder: Path) -> list[Path]:
    """What a release carries: the installer, the service's programs as a zip, and `SHA256SUMS` of both.

    The names have no spaces: GitHub renames an asset that has one, and `SHA256SUMS` would not match it.
    """
    require_empty(folder)
    folder.mkdir(parents=True, exist_ok=True)
    setup = folder / f"luzarix-emulator-{version}-x64-setup.exe"
    shutil.copyfile(installer, setup)
    tools = folder / f"luzarix-emulator-{version}-tools-windows-x86_64.zip"
    with zipfile.ZipFile(tools, "w", zipfile.ZIP_DEFLATED) as archive:
        for path in (*services, notices):
            archive.write(path, path.name)
        for source, name in NOTICES.items():
            archive.write(REPO / source, name)
    sums = folder / "SHA256SUMS"
    sums.write_bytes("".join(f"{sha256(path)}  {path.name}\n" for path in (setup, tools)).encode("ascii"))
    return [setup, tools, sums]


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def report(files: list[Path]) -> None:
    for path in files:
        print(f"{path.name}  {path.stat().st_size} bytes  sha256 {sha256(path)}")


def arguments(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--target-dir", type=Path, help="Cargo output folder (default <dev root>/cargo-target-dist)")
    parser.add_argument("--jobs", type=int)
    parser.add_argument("--strict", action="store_true", help="fail when a program names a folder of this computer")
    parser.add_argument("--assets", type=Path, help="new or empty folder for the files of a release")
    parser.add_argument("--check-version", nargs="?", const="", metavar="TAG", help="only check the versions")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> None:
    options = arguments(argv)
    if options.check_version is not None:
        print(f"version {check_version(options.check_version)}")
        return
    version = None
    if options.assets:
        # Both refusals come before the build, which takes long.
        version = check_version("")
        require_empty(options.assets)
    target = (options.target_dir or dev_path("cargo-target-dist")).resolve()
    env = distribution_environment(target)
    staging = dev_path("staging", "manager")
    staged = stage_services(env, options.jobs, staging)
    # Before the bundle, which takes it in; a component without a usable licence ends the build here.
    notices = third_party_notices.write(staging / THIRD_PARTY)
    installer = build_bundle(env, options.jobs, staged, notices, staging)
    manager = installer.parents[2] / "luzarix-emulator-manager.exe"
    report([installer, manager, *staged])
    scan([manager, *staged], local_folders(target), options.strict)
    if version:
        report(write_assets(installer, staged, notices, version, options.assets))
    print(f"installer: {installer}")


if __name__ == "__main__":
    main()
