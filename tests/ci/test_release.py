# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Tests of the release: the installer script's version check, scan and assets, and the release workflow."""

import hashlib
import importlib.util
import re
import shutil
import zipfile
from pathlib import Path

import pytest
import yaml

REPO = Path(__file__).resolve().parents[2]
SCRIPT = REPO / "apps" / "manager" / "scripts" / "build_installer.py"
spec = importlib.util.spec_from_file_location("build_installer", SCRIPT)
build = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build)


def test_the_repository_states_one_version_and_the_tag_names_it():
    version = build.check_version("")
    assert re.fullmatch(r"\d+\.\d+\.\d+", version)
    assert build.check_version(f"v{version}") == version
    for tag in (version, f"v{version}-rc1", "v0.0.0"):
        with pytest.raises(SystemExit, match="does not name version"):
            build.check_version(tag)


def test_versions_that_differ_are_refused(tmp_path: Path):
    for name in build.versions():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REPO / name, tmp_path / name)
    package = tmp_path / "apps/manager/package.json"
    package.write_text('{"version": "9.9.9"}', encoding="utf-8")
    with pytest.raises(SystemExit, match="the versions differ.*package.json 9.9.9"):
        build.check_version("", tmp_path)


@pytest.mark.parametrize("encoding", ["utf-8", "utf-16-le"])
def test_the_scan_finds_a_folder_of_this_computer(tmp_path: Path, capsys, encoding: str):
    folder = tmp_path / "Secret Folder"
    program = tmp_path / "luzd.exe"
    program.write_bytes(b"MZ\0\0" + (str(folder).upper() + "\\src\\main.rs").encode(encoding))
    build.scan([program], [folder], strict=False)
    assert "WARNING: luzd.exe names this computer" in capsys.readouterr().out
    with pytest.raises(SystemExit, match="not fit for a release"):
        build.scan([program], [folder], strict=True)
    assert "ERROR: luzd.exe" in capsys.readouterr().out


def test_the_scan_finds_the_dev_root_s_namesake_on_another_drive(tmp_path: Path, monkeypatch, capsys):
    monkeypatch.setenv("LUZARIX_DEV_ROOT", str(tmp_path / "DevRoot"))
    program = tmp_path / "gfxstream_backend.dll"
    program.write_bytes(("\\\\".join(["MZ Q:", "devroot", "gfxstream", "host", "render_thread.cpp"])).encode())
    build.scan([program], build.local_folders(), strict=False)
    assert "names this computer: <drive>:/DevRoot" in capsys.readouterr().out


def test_a_clean_program_passes_the_strict_scan(tmp_path: Path):
    program = tmp_path / "luzd.exe"
    program.write_bytes(b"MZ luzarix-emulator/vmm/main.rs")
    build.scan([program], build.local_folders(tmp_path / "target"), strict=True)


def test_the_scan_looks_for_the_target_and_cargo_folders(tmp_path: Path, monkeypatch):
    monkeypatch.setenv("CARGO_HOME", str(tmp_path / "cargo"))
    folders = build.local_folders(tmp_path / "target")
    assert {tmp_path / "cargo", tmp_path / "target", REPO, Path.home()} <= set(folders)


def test_the_assets_of_a_release(tmp_path: Path):
    installer = tmp_path / "Luzarix Emulator_0.1.0_x64-setup.exe"
    installer.write_bytes(b"setup")
    services = []
    for name in build.SERVICES:
        services.append(tmp_path / f"{name}.exe")
        services[-1].write_bytes(name.encode())
    notices = tmp_path / build.THIRD_PARTY
    notices.write_bytes(b"notices")
    assets = build.write_assets(installer, services, notices, "0.1.0", tmp_path / "out")
    assert [path.name for path in assets] == ["luzarix-emulator-0.1.0-x64-setup.exe",
                                              "luzarix-emulator-0.1.0-tools-windows-x86_64.zip", "SHA256SUMS"]
    with zipfile.ZipFile(assets[1]) as archive:
        assert sorted(archive.namelist()) == ["LICENSE.txt", "NOTICE.txt", build.THIRD_PARTY,
                                             "luzctl.exe", "luzd.exe", "luzvm.exe"]
    lines = assets[2].read_bytes().decode("ascii").split("\n")
    assert lines == [f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}" for path in assets[:2]] + [""]


def test_the_assets_folder_must_be_empty(tmp_path: Path):
    (tmp_path / "old.zip").write_bytes(b"old")
    with pytest.raises(SystemExit, match="new or empty"):
        build.main(["--assets", str(tmp_path)])
    assert (tmp_path / "old.zip").is_file()


def test_the_version_option_builds_nothing(capsys):
    build.main(["--check-version"])
    assert capsys.readouterr().out.startswith("version ")


def workflow() -> dict:
    return yaml.safe_load((REPO / ".github/workflows/release.yml").read_text(encoding="utf-8"))


def test_the_release_workflow_pins_its_actions():
    steps = [step for job in workflow()["jobs"].values() for step in job["steps"]]
    used = [step["uses"] for step in steps if "uses" in step]
    assert used and all(re.fullmatch(r"[\w.-]+/[\w.-]+@[0-9a-f]{40}", action) for action in used)


def test_only_the_draft_job_writes_and_only_for_a_pushed_tag():
    flow = workflow()
    assert flow["permissions"] == {"contents": "read"}
    jobs = flow["jobs"]
    assert [name for name, job in jobs.items() if "write" in str(job.get("permissions", ""))] == ["draft"]
    assert jobs["draft"]["if"] == "github.event_name == 'push'"
    text = (REPO / ".github/workflows/release.yml").read_text(encoding="utf-8")
    # A draft, never a pre-release: GitHub's `latest`, which the service reads, does not point to one.
    assert "--draft --verify-tag" in text and "--prerelease" not in text
    assert "--strict" in text and "secrets." not in text
