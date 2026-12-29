# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Android Verified Boot through `avbtool` (the one of the pinned Cuttlefish host package).

Reads what an image carries (`info`), takes a partition footer off, puts a hashtree footer back with
the same salt, algorithm, FEC and properties, and makes a chained vbmeta image again. With an own key
(`resign_hash_footer`, `make_vbmeta` with `chains`) the whole chain of a Cuttlefish image is signed
again: the main vbmeta, the chained vbmeta images and the hash footers of boot / init_boot.
"""

from __future__ import annotations

import os
import re
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

AVBTOOL = Path(os.environ.get("LUZ_AVBTOOL", "/opt/cvd-host/bin/avbtool"))


@dataclass
class Hashtree:
    partition: str
    salt: str
    hash_algorithm: str
    data_block_size: int
    hash_block_size: int
    fec_num_roots: int


@dataclass
class Hash:
    partition: str
    salt: str
    hash_algorithm: str


@dataclass
class Chain:
    partition: str
    rollback_index_location: int


@dataclass
class Info:
    algorithm: str
    rollback_index: int
    rollback_index_location: int
    flags: int
    props: list[tuple[str, str]] = field(default_factory=list)
    hashtrees: list[Hashtree] = field(default_factory=list)
    hashes: list[Hash] = field(default_factory=list)
    chains: list[Chain] = field(default_factory=list)
    original_image_size: int = 0
    image_size: int = 0
    public_key_sha1: str = ""


def _run(*args: str) -> str:
    env = dict(os.environ, PATH=f"{AVBTOOL.parent}:{os.environ.get('PATH', '')}")
    result = subprocess.run([str(AVBTOOL), *args], capture_output=True, text=True, env=env)
    if result.returncode != 0:
        raise RuntimeError(f"avbtool {args[0]} failed: {result.stderr.strip()[-2000:]}")
    return result.stdout


def info(image: Path) -> Info:
    text = _run("info_image", "--image", str(image))

    def number(label: str, default: int = 0) -> int:
        found = re.search(rf"^\s*{re.escape(label)}:\s+(\d+)", text, re.M)
        return int(found.group(1)) if found else default

    algorithm = re.search(r"^Algorithm:\s+(\S+)", text, re.M).group(1)
    result = Info(algorithm, number("Rollback Index"), number("Rollback Index Location"), number("Flags"),
                  original_image_size=number("Original image size"), image_size=number("Image size"))
    key = re.search(r"^Public key \(sha1\):\s+([0-9a-f]+)", text, re.M)
    result.public_key_sha1 = key.group(1) if key else ""
    result.props = re.findall(r"^\s+Prop: (\S+) -> '(.*)'$", text, re.M)
    for block in re.split(r"^\s+Hashtree descriptor:\s*$", text, flags=re.M)[1:]:
        def field_(label: str) -> str:
            return re.search(rf"^\s+{re.escape(label)}:\s+(.*)$", block, re.M).group(1).strip()
        result.hashtrees.append(Hashtree(field_("Partition Name"), field_("Salt"), field_("Hash Algorithm"),
                                         int(field_("Data Block Size").split()[0]),
                                         int(field_("Hash Block Size").split()[0]),
                                         int(field_("FEC num roots"))))
    for block in re.split(r"^\s+Hash descriptor:\s*$", text, flags=re.M)[1:]:
        def hash_field(label: str) -> str:
            return re.search(rf"^\s+{re.escape(label)}:\s+(.*)$", block, re.M).group(1).strip()
        result.hashes.append(Hash(hash_field("Partition Name"), hash_field("Salt"), hash_field("Hash Algorithm")))
    for block in re.split(r"^\s+Chain Partition descriptor:\s*$", text, flags=re.M)[1:]:
        name = re.search(r"^\s+Partition Name:\s+(\S+)", block, re.M).group(1)
        location = int(re.search(r"^\s+Rollback Index Location:\s+(\d+)", block, re.M).group(1))
        result.chains.append(Chain(name, location))
    return result


def descriptor_blocks(image: Path) -> list[str]:
    """The descriptors of a vbmeta image or a partition footer, one text block each (the keys' digests left out),
    sorted: a hashtree descriptor stays one block, so it can be matched to its partition."""
    text = _run("info_image", "--image", str(image))
    body = text.split("Descriptors:", 1)[1] if "Descriptors:" in text else ""
    blocks: list[list[str]] = []
    for line in body.splitlines():
        stripped = line.strip()
        if not stripped:
            continue
        if len(line) - len(line.lstrip()) <= 4 or not blocks:      # a descriptor starts; its fields are deeper
            blocks.append([])
        if not stripped.startswith(("Public key (sha1)", "Digest:")):
            blocks[-1].append(stripped)
    return sorted("\n".join(block) for block in blocks)


def block_partition(block: str) -> str | None:
    """The partition a hashtree descriptor block covers, or None for any other descriptor."""
    if not block.startswith("Hashtree descriptor:"):
        return None
    return next((line.split(":", 1)[1].strip() for line in block.splitlines() if line.startswith("Partition Name:")),
                None)


def erase_footer(image: Path) -> None:
    _run("erase_footer", "--image", str(image))


def _tree_args(tree: Hashtree) -> list[str]:
    args = ["--partition_name", tree.partition, "--hash_algorithm", tree.hash_algorithm, "--salt", tree.salt,
            "--block_size", str(tree.data_block_size)]
    if tree.fec_num_roots:
        return args + ["--fec_num_roots", str(tree.fec_num_roots)]
    return args + ["--do_not_generate_fec"]


def partition_size(image_size: int, tree: Hashtree) -> int:
    """Smallest 4 KiB multiple holding `image_size` bytes plus hashtree, FEC and footer."""
    size = -(-int(image_size * 1.005) // 4096) * 4096
    while True:
        capacity = int(_run("add_hashtree_footer", "--partition_size", str(size), "--calc_max_image_size",
                            *_tree_args(tree)).strip())
        if capacity >= image_size:
            return size
        size += -(-(image_size - capacity) // 4096) * 4096


def add_hashtree_footer(image: Path, tree: Hashtree, props: list[tuple[str, str]]) -> int:
    """Hashtree + FEC footer like the original's; returns the partition size it fills."""
    size = partition_size(image.stat().st_size, tree)
    args = ["add_hashtree_footer", "--image", str(image), "--partition_size", str(size), *_tree_args(tree)]
    for key, value in props:
        args += ["--prop", f"{key}:{value}"]
    _run(*args)
    return size


def make_vbmeta(output: Path, key: Path, like: Info, images: list[Path], padding: int = 4096,
                chains: list[tuple[Chain, Path]] = (), props: list[tuple[str, str]] = ()) -> None:
    """vbmeta image signed with `key`, with the algorithm and rollback index of `like`, the
    descriptors of `images` (partition images with footers), chain descriptors to `chains`' public
    keys (AVB format) and `props`."""
    args = ["make_vbmeta_image", "--output", str(output), "--key", str(key), "--algorithm", like.algorithm,
            "--rollback_index", str(like.rollback_index),
            "--rollback_index_location", str(like.rollback_index_location), "--padding_size", str(padding)]
    for image in images:
        args += ["--include_descriptors_from_image", str(image)]
    for chain, public_key in chains:
        args += ["--chain_partition", f"{chain.partition}:{chain.rollback_index_location}:{public_key}"]
    for name, value in props:
        args += ["--prop", f"{name}:{value}"]
    _run(*args)


def resign_hash_footer(image: Path, key: Path) -> None:
    """The hash footer of `image` (boot, init_boot) again, signed with `key`: same partition size,
    salt, algorithm, rollback index and properties."""
    like = info(image)
    if len(like.hashes) != 1:
        raise RuntimeError(f"{image.name}: expected one hash descriptor, found {len(like.hashes)}")
    descriptor = like.hashes[0]
    erase_footer(image)
    args = ["add_hash_footer", "--image", str(image), "--partition_size", str(like.image_size),
            "--partition_name", descriptor.partition, "--hash_algorithm", descriptor.hash_algorithm,
            "--salt", descriptor.salt, "--key", str(key), "--algorithm", like.algorithm,
            "--rollback_index", str(like.rollback_index),
            "--rollback_index_location", str(like.rollback_index_location)]
    for name, value in like.props:
        args += ["--prop", f"{name}:{value}"]
    _run(*args)


def verify(image: Path, key: Path, chains: list[tuple[Chain, Path]] = ()) -> None:
    """`image`'s own signature checks out with `key`, and each chain descriptor names the expected
    public key (the chained images themselves are checked on their own)."""
    args = ["verify_image", "--image", str(image), "--key", str(key)]
    for chain, public_key in chains:
        args += ["--expected_chain_partition", f"{chain.partition}:{chain.rollback_index_location}:{public_key}"]
    _run(*args)


def struct_size(image: Path) -> int:
    """Header + authentication + auxiliary blocks of `image`'s vbmeta (in a vbmeta image or a footer)."""
    text = _run("info_image", "--image", str(image))
    return sum(int(size) for size in
               re.findall(r"^(?:Header|Authentication|Auxiliary) Block:\s+(\d+) bytes", text, re.M))


def chain_digest(image: Path) -> str:
    """What a bootloader hands Android as `androidboot.vbmeta.digest`: SHA-256 over the main vbmeta and
    every chained one, read from the `<partition>.img` files beside `image`."""
    return _run("calculate_vbmeta_digest", "--image", str(image), "--hash_algorithm", "sha256").strip()


def public_key(key: Path, output: Path) -> Path:
    """The AVB-format public key of `key` (for chain descriptors)."""
    _run("extract_public_key", "--key", str(key), "--output", str(output))
    return output


def public_key_sha1(key: Path, scratch: Path) -> str:
    import hashlib
    _run("extract_public_key", "--key", str(key), "--output", str(scratch))
    return hashlib.sha1(scratch.read_bytes()).hexdigest()
