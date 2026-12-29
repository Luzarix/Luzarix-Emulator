# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds the guest programs of an image, `luzarix-agentd` and `luzarix-binfmt-arm64`: static musl, release.

    python rom/packages/build_guest.py [--target x86_64-unknown-linux-musl]

The flags are those of `.cargo/config.toml` next to this file; the folders of this computer are replaced in the file
names Rust keeps, and a program that still has one ends the run (ADR 0025). Prints the programs' paths and SHA-256.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tomllib
from pathlib import Path

PACKAGES = Path(__file__).resolve().parent
sys.path.insert(0, str(PACKAGES.parents[1] / "tools" / "release"))
import computer_folders  # noqa: E402

PROGRAMS = {"luzarix-agentd": "luzarix-agent/agentd", "luzarix-binfmt-arm64": "luzarix-binfmt"}


def flags(target: str) -> list[str]:
    """The flags of `.cargo/config.toml` for `target`, then the replaced folders: the last matching one wins."""
    config = tomllib.loads((PACKAGES / ".cargo" / "config.toml").read_text(encoding="utf-8"))
    folders = {Path.home(): "home", computer_folders.cargo_home(): "cargo", PACKAGES: "packages"}
    return [*config["target"][target]["rustflags"],
            *(f"--remap-path-prefix={folder}={name}" for folder, name in folders.items())]


def build(folder: Path, name: str, target: str) -> Path:
    # The variable replaces the configuration's flags; its encoded form keeps folder names with spaces whole.
    env = {**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags(target))}
    subprocess.run(["cargo", "build", "--release", "--locked", "--target", target], cwd=folder, env=env, check=True)
    metadata = subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=folder, env=env,
                              check=True, capture_output=True, text=True, encoding="utf-8")
    return Path(json.loads(metadata.stdout)["target_directory"]) / target / "release" / name


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--target", default="x86_64-unknown-linux-musl")
    options = parser.parse_args()
    built = [build(PACKAGES / folder, name, options.target) for name, folder in PROGRAMS.items()]
    computer_folders.scan(built, computer_folders.local_folders(), strict=True)
    for path in built:
        print(f"{path}  {path.stat().st_size} bytes  sha256 {hashlib.sha256(path.read_bytes()).hexdigest()}")


if __name__ == "__main__":
    main()
