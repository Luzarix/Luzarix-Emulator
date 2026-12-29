# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""OS disk of a Cuttlefish image for direct boot: one GPT disk whose partition names match the
first-stage fstab (`fstab.cf.*`: by-name `misc`, `vbmeta*_a`, `super`, `userdata`, `metadata`) and
the services after it (`frp`).

Slot `_a` only. `userdata` and `metadata` start empty: their fstab entries are `formattable`.
"""

from __future__ import annotations

from pathlib import Path

from luzrom import diskimage, gpt

MIB = 1024 * 1024


def partitions(images: Path, userdata_mib: int) -> list[gpt.Partition]:
    """Partition list of the OS disk from an unpacked `*-img-<build>.zip` folder."""
    def image(name: str, part: str) -> gpt.Partition:
        return gpt.Partition(part, 0, images / f"{name}.img")

    return [
        gpt.Partition("misc", MIB),
        image("boot", "boot_a"),
        image("init_boot", "init_boot_a"),
        image("vendor_boot", "vendor_boot_a"),
        image("vbmeta", "vbmeta_a"),
        image("vbmeta_system", "vbmeta_system_a"),
        image("vbmeta_vendor_dlkm", "vbmeta_vendor_dlkm_a"),
        image("vbmeta_system_dlkm", "vbmeta_system_dlkm_a"),
        image("super", "super"),
        gpt.Partition("userdata", userdata_mib * MIB),
        gpt.Partition("metadata", 64 * MIB),
        # Factory reset protection block read by PersistentDataBlockService (`ro.frp.pst`);
        # Cuttlefish keeps it on its persistent disk, system_server stops without it.
        gpt.Partition("frp", MIB),
    ]


def build(images: Path, target: Path, userdata_mib: int = 6144, seed: str = "luzarix-os") -> int:
    """Writes the OS disk to `target`; returns its size in bytes."""
    return diskimage.build(target, partitions(images, userdata_mib), seed)
