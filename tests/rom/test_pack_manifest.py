# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The image pack manifest the pipeline writes (rom/pipeline/pack_manifest.py) meets the pack contract."""

import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))
sys.path.insert(0, str(REPO / "tests" / "contracts"))

import pack_manifest  # noqa: E402
from pack_rules import compatible, pack_rule_errors  # noqa: E402
from schema_tools import DOCS, load_json, schema_errors  # noqa: E402


def _image(tmp_path: Path) -> Path:
    image = tmp_path / "image"
    (image / "img").mkdir(parents=True)
    for rel in ("kernel", "vendor_ramdisk", "generic_ramdisk", "bootconfig.txt", "cmdline.txt", "img/super.img",
                "img/vbmeta.img", "img/vbmeta_system.img", "img/userdata.img", "img/boot.img"):
        (image / rel).write_bytes(rel.encode())
    (image / "IMAGE.json").write_text(json.dumps({"built": "2026-12-01T03:27:38Z"}), encoding="utf-8")
    return image


def test_manifest_meets_the_contract(tmp_path):
    pack = pack_manifest.manifest(_image(tmp_path), "2026.12.1", "https://downloads.example/emulator")
    assert schema_errors("pack.schema.json", pack) == []
    assert pack_rule_errors(pack) == []
    roles = {f["path"]: f["role"] for f in pack["files"]}
    assert roles["kernel"] == "kernel" and roles["vendor_ramdisk"] == roles["generic_ramdisk"] == "initramfs"
    assert roles["img/super.img"] == "super" and roles["img/vbmeta_system.img"] == "vbmeta"
    assert "IMAGE.json" not in roles
    assert pack["android"]["source"]["build_id"] == "16968706" and pack["android"]["signed_with"] == pack_manifest.TEST_KEY
    assert pack["files"][0]["url"].startswith("https://downloads.example/emulator/android-17-x86_64-none/2026.12.1/")
    runtime = load_json(DOCS / "examples" / "pack-runtime-windows-x86_64.json")
    assert compatible(pack, runtime)


def test_signed_with_names_the_own_key(tmp_path):
    image = _image(tmp_path)
    assert pack_manifest.manifest(image, "2026.12.4", "https://x")["android"]["signed_with"] == pack_manifest.TEST_KEY
    (image / "IMAGE.json").write_text(json.dumps({"own_key": True, "key_sha1": "64253f3b47bf5fdd33aad3f4"}),
                                      encoding="utf-8")
    pack = pack_manifest.manifest(image, "2026.12.4", "https://x")
    assert pack["android"]["signed_with"] == "luzarix-emulator.signing.avb"
    assert schema_errors("pack.schema.json", pack) == []


def test_own_kernel_names_its_sources(tmp_path):
    image = _image(tmp_path)
    (image / "IMAGE.json").write_text(json.dumps({"kernel": {"release": "6.12.74-luzarix"}}), encoding="utf-8")
    pack = pack_manifest.manifest(image, "2026.12.7", "https://x")
    assert schema_errors("pack.schema.json", pack) == []
    kernel = [entry for entry in pack["licenses"] if entry["components"][0].startswith("Linux kernel")]
    assert len(kernel) == 1 and kernel[0]["components"][0].startswith("Linux kernel 6.12.74-luzarix")
    assert kernel[0]["sources_url"].startswith("https://android.googlesource.com/kernel/common/+/")
    assert any(component.startswith("kernel/common-modules/virtual-device ") for component in kernel[0]["components"])


def test_features_of_the_image_are_named(tmp_path):
    image = _image(tmp_path)
    assert "features" not in pack_manifest.manifest(image, "2026.12.9", "https://x")["android"]
    (image / "IMAGE.json").write_text(json.dumps({"features": ["layers"]}), encoding="utf-8")
    pack = pack_manifest.manifest(image, "2026.12.9", "https://x")
    assert pack["android"]["features"] == ["layers"] and pack["luz_pack"] == "1.1"
    assert schema_errors("pack.schema.json", pack) == []
