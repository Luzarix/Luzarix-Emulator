# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The SELinux policy of an image, compiled the way init does at boot (`system/core/init/selinux.cpp`).

Android keeps its policy in parts, one or more for each partition, and a compiled one beside them. init takes the compiled
one when it was made of the parts the image has (their hashes lie beside both), and compiles the parts itself otherwise:
0.8 s of every boot. The board adds rules to the product partition, so the source's compiled policy does not fit any more
and the build makes its own. A policy that does not compile fails the build instead of the boot. Linux, `secilc` (WSL
distribution `LuzarixBuild`).
"""

from __future__ import annotations

import hashlib
import os
import subprocess
from pathlib import Path

from . import overlay

SECILC = os.environ.get("LUZ_SECILC", "/opt/selinux-3.11/bin/secilc")   # wsl/build_secilc.sh
SELINUX = "etc/selinux"
COMPILED = "precompiled_sepolicy"
# The parts whose hashes init compares, with the partition's folder that holds `etc`.
HASHED = {"system_a": ("system", "plat"), "system_ext_a": (".", "system_ext"), "product_a": (".", "product")}


def mapping_sha256(selinux_dir: Path, policy: str) -> str:
    """`<partition>_sepolicy_and_mapping.sha256`: the policy followed by its mapping files."""
    digest = hashlib.sha256((selinux_dir / policy).read_bytes())
    for mapping in sorted((selinux_dir / "mapping").glob("*.cil")):
        digest.update(mapping.read_bytes())
    return digest.hexdigest()


def first_line(path: Path) -> str:
    return path.read_text(encoding="utf-8").split("\n", 1)[0].strip()


def parts(roots: dict[str, Path]) -> list[Path]:
    """The files init gives to `secilc`, in its order. `roots`: the partitions' roots by name (`system_a` holds `system/`)."""
    plat, vendor = roots["system_a"] / "system" / SELINUX, roots["vendor_a"] / SELINUX
    version = first_line(vendor / "plat_sepolicy_vers.txt")
    files = [plat / "plat_sepolicy.cil", plat / "mapping" / f"{version}.cil"]
    optional = [plat / "mapping" / f"{version}.compat.cil"]
    for name in ("system_ext", "product"):
        selinux = roots[f"{name}_a"] / SELINUX
        optional += [selinux / f"{name}_sepolicy.cil", selinux / "mapping" / f"{version}.cil"]
        if name == "system_ext":
            optional.append(selinux / "mapping" / f"{version}.compat.cil")
    files += [path for path in optional if path.is_file()]
    files += [vendor / "plat_pub_versioned.cil", vendor / "vendor_sepolicy.cil"]
    optional = [roots["odm_a"] / SELINUX / "odm_sepolicy.cil"] if "odm_a" in roots else []
    # Labels of kernel files the platform learned later than this vendor's version.
    labels = vendor / "genfs_labels_version.txt"
    if labels.is_file():
        optional.append(plat / f"plat_sepolicy_genfs_{first_line(labels)}.cil")
    return files + [path for path in optional if path.is_file()]


def compile_parts(roots: dict[str, Path], output: Path) -> None:
    args = [SECILC, "-m", "-M", "true", "-G", "-N", "-c", "30", "-o", str(output), "-f", "/dev/null",
            *[str(path) for path in parts(roots)]]
    result = subprocess.run(args, capture_output=True, text=True)
    if result.returncode != 0:
        raise RuntimeError(f"SELinux policy does not compile: {(result.stderr or result.stdout).strip()[-3000:]}")


def hashes(roots: dict[str, Path]) -> dict[str, str]:
    """What has to lie beside a policy compiled from these partitions: file name and content."""
    found = {}
    for name, (folder, part) in HASHED.items():
        stated = f"{part}_sepolicy_and_mapping.sha256"
        path = roots[name] / folder / SELINUX / stated
        if path.is_file():
            found[f"{COMPILED}.{stated}"] = first_line(path) + "\n"
    return found


def home(roots: dict[str, Path]) -> str:
    """The partition whose compiled policy init takes: odm when it has one, else vendor."""
    has = "odm_a" in roots and (roots["odm_a"] / SELINUX / COMPILED).is_file()
    return "odm_a" if has else "vendor_a"


def put(tree: Path, compiled: Path, beside: dict[str, str]) -> list[str]:
    """Lays the compiled policy and its hashes into a partition; returns the paths it did not have."""
    selinux = tree / SELINUX
    added = [] if selinux.is_dir() else [overlay.add_dir(tree, SELINUX)]
    for old in selinux.glob(f"{COMPILED}*"):
        if old.name != COMPILED and old.name not in beside:
            raise RuntimeError(f"{old.name} is a hash init may compare, and the image's parts do not state it")
    for name, content in {COMPILED: compiled.read_bytes(), **{k: v.encode() for k, v in beside.items()}}.items():
        target = selinux / name
        if target.is_file():
            target.write_bytes(content)                      # keeps owner, mode and label
            continue
        source = compiled.with_name(name)
        source.write_bytes(content)
        added.append(overlay.add_file(source, tree, f"{SELINUX}/{name}"))
    return added
