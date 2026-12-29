# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The board's guest Vulkan driver in the vendor partition (stage A9, ADR 0020).

The Cuttlefish image carries its gfxstream Vulkan driver (`vulkan.ranchu.so`, Mesa of the AOSP base) and SwiftShader
(`vulkan.pastel.so`) in the bootstrap vendor APEX `com.google.cf.vulkan`, whose `on init` sets `ro.vulkan.apex`; the
Vulkan loader then takes the driver from the APEX. The board's driver (`rom/packages/luzarix-gfxstream-vk`) goes to
`/vendor/lib64/hw/vulkan.ranchu.so` (labelled `same_process_hal_file` by the vendor's own `file_contexts`), its
licence notices to `/vendor/etc/luzarix-gfxstream-vk/NOTICE`, and `rom/overlay/vendor/etc/init/luzarix-vulkan.rc`
sets `ro.vulkan.apex` empty at `early-init` in the GPU mode: the loader then loads the built-in driver of /vendor.
The CPU modes keep SwiftShader from the APEX. The driver needs only LLNDK libraries and `libhardware` (on vendor).
"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

from luzrom import overlay

DRIVER = "vulkan.ranchu.so"
STAMP = "vulkan.ranchu.json"
NOTICE = "NOTICE"
VENDOR_PATH = f"lib64/hw/{DRIVER}"
NOTICE_DIR = "etc/luzarix-gfxstream-vk"
OVERLAY = Path(__file__).resolve().parents[2] / "overlay" / "vendor"


def catalog(folder: Path) -> dict:
    """The driver's stamp (`vulkan.ranchu.json` of `build_driver.sh`), checked against the file; NOTICE required."""
    stamp = json.loads((folder / STAMP).read_text(encoding="utf-8"))
    driver = folder / DRIVER
    if stamp.get("file") != DRIVER or not driver.is_file():
        raise ValueError(f"guest Vulkan driver {folder}: no {DRIVER}")
    actual = hashlib.sha256(driver.read_bytes()).hexdigest()
    if actual != stamp.get("sha256"):
        raise ValueError(f"guest Vulkan driver {folder}: sha256 {actual}, the stamp says {stamp.get('sha256')}")
    if not (folder / NOTICE).is_file():
        raise ValueError(f"guest Vulkan driver {folder}: no {NOTICE} (build_driver.sh writes it)")
    summary = {key: stamp[key] for key in ("sha256", "size_bytes", "mesa_commit", "android_api", "transport")}
    if "patches" in stamp:                     # the Mesa patches of the recipe, by name and SHA-256
        summary["patches"] = stamp["patches"]
    return summary


def add(tree: Path, folder: Path) -> list[str]:
    """Copies the driver, its notices and the loader rule into a vendor partition tree; returns the added paths."""
    catalog(folder)
    added = overlay.add_tree(OVERLAY, tree, "etc")
    added.append(overlay.add_file(folder / DRIVER, tree, VENDOR_PATH))
    added.append(overlay.add_dir(tree, NOTICE_DIR))
    added.append(overlay.add_file(folder / NOTICE, tree, f"{NOTICE_DIR}/{NOTICE}"))
    return added
