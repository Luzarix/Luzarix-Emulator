# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The AVB chain of a rebuilt image (stage A3): signed again with an own key, and the vbmeta digest a bootloader
passes to Android."""

from __future__ import annotations

import shutil
from pathlib import Path

from . import avb

# With an own key (not the one the source's vbmeta chains to) the whole chain is signed again: the
# hash footers of these images, these chained vbmeta images (from their super partition), the main vbmeta.
OWN_KEY_HASH_FOOTERS = ("boot", "init_boot")
OWN_KEY_CHAINED_VBMETA = {"vbmeta_system_dlkm": "system_dlkm_a", "vbmeta_vendor_dlkm": "vendor_dlkm_a"}


def sign(source: Path, out: Path, key: Path, images: dict[str, Path], work: Path) -> list[str]:
    """Own key: boot / init_boot footers, the chained vbmeta images and the main vbmeta signed with
    `key`; the main vbmeta keeps every descriptor of the source's (checked) with chain descriptors to
    our public key. Returns the file names written to `out`."""
    written = []
    for name in OWN_KEY_HASH_FOOTERS:
        target = out / f"{name}.img"
        shutil.copyfile(source / f"{name}.img", target)
        avb.resign_hash_footer(target, key)
        avb.verify(target, key)
        written.append(target.name)
    for name, partition in OWN_KEY_CHAINED_VBMETA.items():
        avb.make_vbmeta(out / f"{name}.img", key, avb.info(source / f"{name}.img"), [images[partition]])
        written.append(f"{name}.img")
    main = avb.info(source / "vbmeta.img")
    footers = [source / "vendor_boot.img"] if any(h.partition == "vendor_boot" for h in main.hashes) else []
    footers += [images[f"{tree.partition}_a"] for tree in main.hashtrees]
    carried = {prop for image in footers for prop in avb.info(image).props}
    public = avb.public_key(key, work / "key.avbpubkey")
    avb.make_vbmeta(out / "vbmeta.img", key, main, footers, chains=[(chain, public) for chain in main.chains],
                    props=[prop for prop in main.props if prop not in carried])
    # Every descriptor of the source's, except that a hashtree descriptor is the one of the partition image it covers
    # (the same as the source's for a partition the pipeline left alone; new for a rebuilt one, such as vendor).
    trees = {tree.partition for tree in main.hashtrees}
    expected = [block for block in avb.descriptor_blocks(source / "vbmeta.img") if avb.block_partition(block) not in trees]
    expected += [block for name in sorted(trees) for block in avb.descriptor_blocks(images[f"{name}_a"])
                 if avb.block_partition(block) == name]
    expected, built = sorted(expected), avb.descriptor_blocks(out / "vbmeta.img")
    if expected != built:
        missing = sorted(set(expected) - set(built))
        extra = sorted(set(built) - set(expected))
        raise RuntimeError(f"main vbmeta differs from the source's: missing {missing[:6]}, extra {extra[:6]}")
    # verify_image reads the images the descriptors cover from the vbmeta's folder: gather them there.
    check = work / "verify"
    check.mkdir(exist_ok=True)
    parts = {"vbmeta": out / "vbmeta.img", "vendor_boot": source / "vendor_boot.img"}
    parts.update({tree.partition: images[f"{tree.partition}_a"] for tree in main.hashtrees})
    for name, partition in OWN_KEY_CHAINED_VBMETA.items():
        parts[name] = out / f"{name}.img"
        parts[partition.removesuffix("_a")] = images[partition]
    for name, image in parts.items():
        (check / f"{name}.img").unlink(missing_ok=True)
        (check / f"{name}.img").symlink_to(image)
    avb.verify(check / "vbmeta.img", key, [(chain, public) for chain in main.chains])
    for name in OWN_KEY_CHAINED_VBMETA:
        avb.verify(check / f"{name}.img", key)
    written.append("vbmeta.img")
    return written


def boot_params(source: Path, out: Path, work: Path) -> dict[str, str]:
    """`androidboot.vbmeta.{digest,hash_alg,size}` of the image's chain, as a bootloader passes them:
    first-stage init checks the vbmeta it loads against them (Android's `ro.boot.vbmeta.digest`)."""
    check = work / "digest"
    check.mkdir(exist_ok=True)
    main = avb.info(source / "vbmeta.img")
    names = ["vbmeta", *(chain.partition for chain in main.chains)]
    for name in names:
        image = out / f"{name}.img" if (out / f"{name}.img").exists() else source / f"{name}.img"
        (check / f"{name}.img").unlink(missing_ok=True)
        (check / f"{name}.img").symlink_to(image)
    size = sum(avb.struct_size(check / f"{name}.img") for name in names)
    return {"androidboot.vbmeta.digest": avb.chain_digest(check / "vbmeta.img"),
            "androidboot.vbmeta.hash_alg": "sha256", "androidboot.vbmeta.size": str(size)}
