# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The Luzarix guest kernel in an image (stage A3): the source's kernel and every module it ships replaced by an
own build (`rom/kernel/build_kernel.sh`).

The image keeps its module lists (`modules.load`, `modules.dep` with its partitions' paths, `modules.alias`,
`modules.softdep`, `modules.options`, `modules.blocklist`): each module is replaced by the same-name module of the
build, after a check that the build has every one and that their dependencies match — the build is of the same
sources, only its configuration differs (`rom/kernel/luzarix.fragment`). Modules live flat in `lib/modules` of the
vendor ramdisk (first stage), system_dlkm (GKI modules) and vendor_dlkm (the board's).

`boot.img` and `vendor_boot.img` keep the source's kernel and ramdisk: direct boot reads `kernel` and
`vendor_ramdisk` of the image folder (`luz-device`, `assemble.rs`).
"""

from __future__ import annotations

import hashlib
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path

from . import cpio

MODULES = "lib/modules"
PARTITIONS = ("system_dlkm_a", "vendor_dlkm_a")         # rebuilt with their modules replaced
LZ4_RAMDISK = ("-l", "-12", "--favor-decSpeed")     # how the AOSP build compresses ramdisks
SIGNATURE_MARK = b"~Module signature appended~\n"     # the end of a signed module (kernel module_signature.h)


@dataclass
class Build:
    """The output folder of build_kernel.sh."""
    root: Path
    release: str
    modules: dict[str, Path]            # file name -> module
    deps: dict[str, set[str]]           # file name -> file names of the modules it depends on


def dependencies(modules_dep: str) -> dict[str, set[str]]:
    """`modules.dep` (`path: path path ...`) by file name: the image's lists use its partitions' absolute paths,
    depmod paths under the release folder."""
    result = {}
    for line in modules_dep.splitlines():
        if ":" in line:
            module, deps = line.split(":", 1)
            result[Path(module).name] = {Path(dep).name for dep in deps.split()}
    return result


def load(root: Path) -> Build:
    release = (root / "release.txt").read_text(encoding="utf-8").strip()
    tree = root / "modules" / MODULES / release
    modules: dict[str, Path] = {}
    for path in sorted(tree.rglob("*.ko")):
        if path.name in modules:
            raise RuntimeError(f"kernel build: two modules named {path.name}: {modules[path.name]}, {path}")
        modules[path.name] = path
    if not modules:
        raise RuntimeError(f"kernel build: no modules in {tree}")
    unsigned = [name for name, path in modules.items() if not path.read_bytes().endswith(SIGNATURE_MARK)]
    if unsigned:
        raise RuntimeError(f"kernel build: {len(unsigned)} unsigned modules (CONFIG_MODULE_SIG_ALL), {unsigned[:5]}")
    return Build(root, release, modules, dependencies((tree / "modules.dep").read_text(encoding="utf-8")))


def check(build: Build, modules_dep: str, present: list[str], where: str,
          first_stage: frozenset[str] = frozenset()) -> list[str]:
    """Problems with replacing the modules `present` in a folder of the image, listed by its `modules.dep`.
    A list may also name the modules of other partitions (vendor_dlkm's names system_dlkm's): every module it
    names is checked. The lists of the second stage leave out the modules of the vendor ramdisk (`first_stage`,
    loaded before), so the build may depend on those too."""
    listed = dependencies(modules_dep)
    problems = [f"{where}: {name} is not in modules.dep" for name in present if name not in listed]
    for name, deps in listed.items():
        built = build.deps.get(name, set())
        if name not in build.modules:
            problems.append(f"{where}: {name} is not in the kernel build")
        elif not deps <= built or not built - deps <= first_stage:
            problems.append(f"{where}: {name} depends on {sorted(built)} in the build, on {sorted(deps)} in the image")
    return problems


def _raise(problems: list[str]) -> None:
    if problems:
        raise RuntimeError("kernel modules differ from the image's:\n  " + "\n  ".join(problems[:40]))


class TreeModules:
    """Overlay of a dlkm partition tree (build_image `rebuild`): its modules replaced, nothing added."""

    def __init__(self, build: Build, first_stage: frozenset[str]) -> None:
        self.build = build
        self.first_stage = first_stage
        self.replaced: dict[str, int] = {}

    def apply(self, tree: Path, partition: str) -> list[str]:
        folder = tree / MODULES
        present = sorted(path.name for path in folder.glob("*.ko"))
        modules_dep = (folder / "modules.dep").read_text(encoding="utf-8")
        _raise(check(self.build, modules_dep, present, partition, self.first_stage))
        for name in present:
            shutil.copyfile(self.build.modules[name], folder / name)    # keeps the file's owner and mode
        self.replaced[partition] = len(present)
        return []


def ramdisk(source: Path, target: Path, build: Build) -> frozenset[str]:
    """The vendor ramdisk `source` with its modules replaced, compressed as the AOSP build does, into `target`.
    Returns the names of its modules."""
    data = subprocess.run(["lz4", "-dc", str(source)], capture_output=True, check=True).stdout
    entries = {entry.name: entry for entry in cpio.entries(data)}
    names = sorted(name for name in entries if name.startswith(MODULES + "/") and name.endswith(".ko"))
    modules_dep = entries[f"{MODULES}/modules.dep"].data.decode("utf-8")
    _raise(check(build, modules_dep, [Path(name).name for name in names], "vendor_ramdisk"))
    files = {name: build.modules[Path(name).name].read_bytes() for name in names}
    rewritten, replaced = cpio.replace_files(data, files)
    if set(replaced) != set(names):
        raise RuntimeError(f"vendor_ramdisk: replaced {len(set(replaced))} of {len(names)} modules")
    compressed = subprocess.run(["lz4", *LZ4_RAMDISK, "-c"], input=rewritten, capture_output=True, check=True).stdout
    target.unlink(missing_ok=True)                  # may be a link to the source's file
    target.write_bytes(compressed)
    return frozenset(Path(name).name for name in names)


def install(build: Build, source: Path, out: Path) -> tuple[dict, TreeModules]:
    """`kernel` and `vendor_ramdisk` of the image folder `out`, from the build and the source image folder.
    Returns the report and the overlay of the dlkm partitions."""
    out.mkdir(parents=True, exist_ok=True)
    kernel = out / "kernel"
    kernel.unlink(missing_ok=True)
    shutil.copyfile(build.root / "bzImage", kernel)
    first_stage = ramdisk(source / "vendor_ramdisk", out / "vendor_ramdisk", build)
    report = {"release": build.release, "kernel_sha256": hashlib.sha256(kernel.read_bytes()).hexdigest(),
              "modules": {"vendor_ramdisk": len(first_stage)}}
    return report, TreeModules(build, first_stage)
