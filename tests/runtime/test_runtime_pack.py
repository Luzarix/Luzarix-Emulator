# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The runtime pack builder (ADR 0018, docs/packs.md): the import check of its DLLs and its manifest."""

import json
import shutil
import sys
from pathlib import Path

from jsonschema import Draft202012Validator

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "host" / "runtime" / "tools"))

import build_pack  # noqa: E402


def test_imports_are_read_from_the_pe_import_table():
    names = [name.lower() for name in build_pack.imports(Path(sys.executable))]
    assert any(name.startswith("python3") for name in names)


def test_a_missing_or_debug_library_is_named(tmp_path):
    shutil.copy2(sys.executable, tmp_path / "host.exe")              # imports python3xx.dll, not in the pack
    found = build_pack.problems(tmp_path, allow_debug=False, system=tmp_path / "no-system")
    assert any("python3" in line.lower() and "neither in the pack" in line for line in found)
    python_dll = next(Path(sys.executable).parent.glob("python3??.dll"))
    shutil.copy2(python_dll, tmp_path / python_dll.name)
    assert not any(python_dll.name.lower() in line.lower() for line in
                   build_pack.problems(tmp_path, allow_debug=False))


def test_the_visual_cpp_runtime_is_a_system_prerequisite(tmp_path):
    python_dll = next(Path(sys.executable).parent.glob("python3??.dll"))        # imports VCRUNTIME140.dll
    assert "vcruntime140.dll" in [name.lower() for name in build_pack.imports(python_dll)]
    shutil.copy2(python_dll, tmp_path / python_dll.name)
    found = build_pack.problems(tmp_path, allow_debug=False, system=tmp_path / "no-system")
    assert found and not any("vcruntime140" in line.lower() for line in found)   # others are still named
    assert set(build_pack.SYSTEM_PREREQUISITES) == {"msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"}


def test_the_manifest_follows_the_pack_schema(tmp_path):
    (tmp_path / "lib64" / "vulkan").mkdir(parents=True)
    (tmp_path / "third-party" / "GLib").mkdir(parents=True)
    for name in ("crosvm.exe", "gfxstream_backend.dll", "lib64/vulkan/vk_swiftshader_icd.json",
                 "third-party/GLib/COPYING"):
        (tmp_path / name).write_bytes(b"x")
    licenses = build_pack.LICENSES + [{"spdx": "LGPL-2.1-or-later", "components": ["GLib"]}]
    manifest = build_pack.manifest(tmp_path, "0.2.0", "https://downloads.example/emulator/", licenses)
    schema = json.loads((REPO / "docs" / "pack.schema.json").read_text(encoding="utf-8"))
    assert list(Draft202012Validator(schema).iter_errors(manifest)) == []
    glib = next(entry for entry in manifest["licenses"] if entry["components"] == ["GLib"])
    assert glib["sources_url"] == "https://downloads.example/emulator/runtime-windows-x86_64/0.2.0/sources/"
    roles = {item["path"]: item["role"] for item in manifest["files"]}
    assert roles == {"crosvm.exe": "luzvm", "gfxstream_backend.dll": "library",
                     "lib64/vulkan/vk_swiftshader_icd.json": "other", "third-party/GLib/COPYING": "license"}
    assert manifest["files"][0]["url"] == "https://downloads.example/emulator/runtime-windows-x86_64/0.2.0/crosvm.exe"


def test_the_pack_names_what_its_crosvm_can_do(tmp_path):
    crosvm = tmp_path / "crosvm.exe"
    crosvm.write_bytes(b"MZ an older crosvm")
    assert build_pack.features(crosvm) == []
    crosvm.write_bytes(b"MZ \0LUZ_GUEST_BLOCKS\0")
    assert build_pack.features(crosvm) == ["memory_return"]
    crosvm.write_bytes(b"MZ \0LUZ_GUEST_BLOCKS\0LUZ_SOUND\0")
    assert build_pack.features(crosvm) == ["memory_return", "host_sound"]
    crosvm.write_bytes(b"MZ \0the time of the VM did not stop\0")
    assert build_pack.features(crosvm) == ["snapshots"]


def test_prebuilt_third_party_binaries_are_named(tmp_path):
    vulkan = tmp_path / "lib64" / "vulkan"
    vulkan.mkdir(parents=True)
    (tmp_path / "libslirp-0.dll").write_bytes(b"MZ GCC: (Rev1, Built by MSYS2 project) 12.2.0")
    (vulkan / "vk_swiftshader.dll").write_bytes(b"MZ")
    found = build_pack.spike_inputs(tmp_path)
    assert len(found) == 2 and "MSYS2" in found[0] and "SwiftShader" not in found[0]
    (tmp_path / "libslirp-0.dll").write_bytes(b"MZ clang-cl build")
    (vulkan / "vk_swiftshader_icd.json").write_text("{}", encoding="utf-8")
    stamp = {"files": [{"name": name, "sha256": build_pack.sha256(vulkan / name)} for name in build_pack.SWIFTSHADER]}
    (vulkan / "swiftshader.json").write_text(json.dumps(stamp), encoding="utf-8")
    assert build_pack.spike_inputs(tmp_path) == []
    (vulkan / "vk_swiftshader.dll").write_bytes(b"MZ another build")
    assert build_pack.spike_inputs(tmp_path) == ["vk_swiftshader.dll is not the file its swiftshader.json names"]


def test_a_libslirp_build_is_taken_by_its_stamp(tmp_path):
    (tmp_path / "slirp-0.dll").write_bytes(b"MZ slirp")
    stamp = {"files": [{"name": "slirp-0.dll", "sha256": build_pack.sha256(tmp_path / "slirp-0.dll")}],
             "licenses": [{"spdx": "BSD-3-Clause", "components": ["libslirp"], "dlls": ["slirp-0.dll"]}]}
    (tmp_path / "libslirp.json").write_text(json.dumps(stamp), encoding="utf-8")
    assert build_pack.libslirp(tmp_path)["licenses"][0]["components"] == ["libslirp"]
    (tmp_path / "slirp-0.dll").write_bytes(b"MZ changed")
    try:
        build_pack.libslirp(tmp_path)
    except SystemExit as error:
        assert "not the file" in str(error)
    else:
        raise AssertionError("a changed DLL was taken")
