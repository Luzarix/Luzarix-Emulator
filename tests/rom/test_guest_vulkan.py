# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The board's guest Vulkan driver in the vendor partition (rom/pipeline/luzrom/vulkan.py, ADR 0020)."""

import hashlib
import json
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import overlay, vulkan  # noqa: E402


def driver_build(tmp_path: Path, data: bytes = b"\x7fELF driver") -> Path:
    folder = tmp_path / "driver"
    folder.mkdir()
    (folder / "vulkan.ranchu.so").write_bytes(data)
    stamp = {"file": "vulkan.ranchu.so", "sha256": hashlib.sha256(data).hexdigest(), "size_bytes": len(data),
             "mesa_commit": "8be58d950fd37d53c0809b639972d95176daa98a", "android_api": 37,
             "meson_options": ["-Dvulkan-drivers=gfxstream"], "transport": "virtio-gpu (no goldfish)"}
    (folder / "vulkan.ranchu.json").write_text(json.dumps(stamp), encoding="utf-8")
    (folder / "NOTICE").write_text("Mesa: MIT\n", encoding="utf-8")
    return folder


def vendor_tree(tmp_path: Path) -> Path:
    tree = tmp_path / "vendor"
    for part in ("lib64/hw", "etc/init"):
        (tree / part).mkdir(parents=True)
    return tree


def test_driver_rule_and_notice_go_to_vendor(tmp_path, monkeypatch):
    monkeypatch.setattr(overlay.os, "chown", lambda *args, **kwargs: None, raising=False)
    tree = vendor_tree(tmp_path)
    added = vulkan.add(tree, driver_build(tmp_path))
    assert added == ["/etc/init/luzarix-vulkan.rc", "/lib64/hw/vulkan.ranchu.so", "/etc/luzarix-gfxstream-vk",
                     "/etc/luzarix-gfxstream-vk/NOTICE"]
    assert (tree / "lib64/hw/vulkan.ranchu.so").read_bytes() == b"\x7fELF driver"
    rule = (tree / "etc/init/luzarix-vulkan.rc").read_text(encoding="utf-8")
    # Only the GPU mode leaves the APEX; set before the APEX's own `on init`.
    assert "on early-init && property:ro.boot.hardware.vulkan=ranchu" in rule
    assert 'setprop ro.vulkan.apex ""' in rule


def test_catalog_is_the_stamp(tmp_path):
    summary = vulkan.catalog(driver_build(tmp_path))
    assert summary["mesa_commit"].startswith("8be58d95") and summary["android_api"] == 37
    assert "meson_options" not in summary


def test_driver_that_differs_from_its_stamp_is_refused(tmp_path):
    folder = driver_build(tmp_path)
    (folder / "vulkan.ranchu.so").write_bytes(b"another build")
    with pytest.raises(ValueError, match="sha256"):
        vulkan.catalog(folder)


def test_driver_without_notice_is_refused(tmp_path):
    folder = driver_build(tmp_path)
    (folder / "NOTICE").unlink()
    with pytest.raises(ValueError, match="NOTICE"):
        vulkan.catalog(folder)


def test_vendor_contexts_label_the_rebuilt_vendor():
    from luzrom import partition
    assert partition.FILE_CONTEXTS["vendor_a"] == ("/vendor", "etc/selinux/vendor_file_contexts")
    assert partition.MOUNT_POINTS["vendor_a"] == "/vendor"


VBMETA_INFO = """Minimum libavb version:   1.0
Descriptors:
    Chain Partition descriptor:
      Partition Name:          boot
      Rollback Index Location: 2
      Public key (sha1):       2597c218aae470a130f61162feaae70afd97f011
      Flags:                   0
    Prop: com.android.build.vendor.os_version -> '17'
    Hashtree descriptor:
      Image Size:            282435584 bytes
      Partition Name:        vendor
      Root Digest:           240730de
    Hashtree descriptor:
      Image Size:            3000 bytes
      Partition Name:        odm
      Root Digest:           11
"""


def test_vbmeta_descriptors_are_compared_per_block(monkeypatch):
    from luzrom import avb
    monkeypatch.setattr(avb, "_run", lambda *args: VBMETA_INFO)
    blocks = avb.descriptor_blocks(Path("vbmeta.img"))
    assert len(blocks) == 4
    assert [avb.block_partition(block) for block in blocks].count("vendor") == 1
    chain = next(block for block in blocks if block.startswith("Chain"))
    assert "Public key" not in chain and "Partition Name:          boot" in chain
