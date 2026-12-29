# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The compiled SELinux policy of an image: which parts it is made of, and what lies beside it."""

import os
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))

from luzrom import sepolicy  # noqa: E402

VERSION = "202604"


def write(root: Path, name: str, text: str = "x") -> None:
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


@pytest.fixture
def roots(tmp_path):
    system, vendor = tmp_path / "system_a", tmp_path / "vendor_a"
    for name in ("plat_sepolicy.cil", f"mapping/{VERSION}.cil", "mapping/202504.cil", f"plat_sepolicy_genfs_{VERSION}.cil",
                 "plat_sepolicy_genfs_202704.cil"):
        write(system, f"system/etc/selinux/{name}")
    write(system, "system/etc/selinux/plat_sepolicy_and_mapping.sha256", "aa\n")
    for name in ("system_ext", "product"):
        write(tmp_path / f"{name}_a", f"etc/selinux/{name}_sepolicy.cil")
        write(tmp_path / f"{name}_a", f"etc/selinux/{name}_sepolicy_and_mapping.sha256", f"{name}\n")
    write(tmp_path / "product_a", f"etc/selinux/mapping/{VERSION}.cil")
    for name in ("plat_pub_versioned.cil", "vendor_sepolicy.cil"):
        write(vendor, f"etc/selinux/{name}")
    write(vendor, "etc/selinux/plat_sepolicy_vers.txt", f"{VERSION}\n")
    write(tmp_path / "odm_a", "etc/build.prop")
    return {name: tmp_path / name for name in ("system_a", "system_ext_a", "product_a", "vendor_a", "odm_a")}


def names(roots):
    return [path.name for path in sepolicy.parts(roots)]


def test_the_parts_are_those_init_reads(roots):
    base = ["plat_sepolicy.cil", f"{VERSION}.cil", "system_ext_sepolicy.cil", "product_sepolicy.cil", f"{VERSION}.cil",
            "plat_pub_versioned.cil", "vendor_sepolicy.cil"]
    assert names(roots) == base
    write(roots["odm_a"], "etc/selinux/odm_sepolicy.cil")
    write(roots["system_a"], f"system/etc/selinux/mapping/{VERSION}.compat.cil")
    write(roots["vendor_a"], "etc/selinux/genfs_labels_version.txt", f"{VERSION}\n")
    assert names(roots) == [*base[:2], f"{VERSION}.compat.cil", *base[2:], "odm_sepolicy.cil",
                            f"plat_sepolicy_genfs_{VERSION}.cil"]


def test_the_compiled_policy_goes_where_init_looks_first(roots):
    assert sepolicy.home(roots) == "vendor_a"
    write(roots["odm_a"], "etc/selinux/precompiled_sepolicy")
    assert sepolicy.home(roots) == "odm_a"
    assert sepolicy.home({name: root for name, root in roots.items() if name != "odm_a"}) == "vendor_a"


def test_the_hashes_are_those_of_the_images_parts(roots, tmp_path, monkeypatch):
    monkeypatch.setattr(os, "chown", lambda *_: None, raising=False)
    beside = sepolicy.hashes(roots)
    assert beside == {
        "precompiled_sepolicy.plat_sepolicy_and_mapping.sha256": "aa\n",
        "precompiled_sepolicy.system_ext_sepolicy_and_mapping.sha256": "system_ext\n",
        "precompiled_sepolicy.product_sepolicy_and_mapping.sha256": "product\n"}
    compiled = tmp_path / "precompiled_sepolicy"
    compiled.write_bytes(b"policy")
    odm = roots["odm_a"]
    write(odm, "etc/selinux/precompiled_sepolicy", "of the source")
    write(odm, "etc/selinux/precompiled_sepolicy.product_sepolicy_and_mapping.sha256", "other\n")
    added = sepolicy.put(odm, compiled, beside)
    assert added == ["/etc/selinux/precompiled_sepolicy.plat_sepolicy_and_mapping.sha256",
                     "/etc/selinux/precompiled_sepolicy.system_ext_sepolicy_and_mapping.sha256"]
    selinux = odm / "etc" / "selinux"
    assert (selinux / "precompiled_sepolicy").read_bytes() == b"policy"
    for name, content in beside.items():
        assert (selinux / name).read_bytes() == content.encode()


def test_a_hash_the_image_does_not_state_is_refused(roots, tmp_path):
    compiled = tmp_path / "precompiled_sepolicy"
    compiled.write_bytes(b"policy")
    write(roots["odm_a"], "etc/selinux/precompiled_sepolicy.other_sepolicy_and_mapping.sha256")
    with pytest.raises(RuntimeError, match="other_sepolicy"):
        sepolicy.put(roots["odm_a"], compiled, sepolicy.hashes(roots))
