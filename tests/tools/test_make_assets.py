# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The release's assets (`tools/release/make_assets.py`, ADR 0028): compression, parts, manifests, the catalog and its
signatures, the refusals without a real key — and the proof of the format: `luz-fetch` installs what the tool made."""

import base64
import hashlib
import io
import json
import platform
import random
import shutil
import sys
import tarfile
from pathlib import Path

import pytest
import zstandard
from cryptography.hazmat.primitives import serialization

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools" / "release"))
import asset_catalog  # noqa: E402
import asset_check  # noqa: E402
import asset_files  # noqa: E402
import asset_signing  # noqa: E402
import make_assets  # noqa: E402

SOURCE = "https://github.com/example/luzarix-emulator/releases"
NOISE = random.Random(7).randbytes(50_000)
RUNTIME = {"crosvm.exe": ("luzvm", b"crosvm " * 9000), "luz-net.exe": ("other", NOISE),
           "third-party/libslirp/COPYING": ("license", b"text\n" * 40)}
IMAGE = {"kernel": ("kernel", b"kernel " * 5000), "vendor_ramdisk": ("initramfs", b"ramdisk " * 3000),
         "img/super.img": ("super", bytes(200_000) + NOISE)}


def built(folder: Path, kind: str) -> Path:
    """A built pack folder with its `pack.json`, as the build scripts write it."""
    files = []
    for name, (role, data) in (RUNTIME if kind == "runtime" else IMAGE).items():
        (folder / name).parent.mkdir(parents=True, exist_ok=True)
        (folder / name).write_bytes(data)
        files.append({"path": name, "role": role, "url": f"https://downloads.luzarix.invalid/{name}",
                      "sha256": hashlib.sha256(data).hexdigest(), "size_bytes": len(data)})
    pack = {"luz_pack": "1.1", "id": "runtime-windows-x86_64", "kind": kind, "version": "0.2.8",
            "platform": {"os": "windows", "arch": "x86_64"}, "lvb": {"major": 1, "minor_min": 0, "minor_max": 1},
            "files": files, "licenses": [
                {"spdx": "BSD-3-Clause", "components": ["crosvm"]},
                {"spdx": "LGPL-2.1-or-later", "components": ["GLib"], "sources_url": "https://luzarix.invalid/sources/"}]}
    if kind == "image":
        pack |= {"id": "android-17-x86_64-none", "version": "2026.12.15", "platform": {"arch": "x86_64"},
                 "requires": {"runtime": "0.1.0"}, "android": {
                     "version": "17", "api_level": 37, "variant": "none", "signed_with": "aosp.testkey-rsa4096",
                     "source": {"branch": "main", "target": "phone-userdebug", "build_id": "1"}}}
        pack["licenses"][1] = {"spdx": "GPL-2.0-only", "components": ["Linux kernel"], "sources_url": "https://x.invalid/"}
    (folder / "pack.json").write_text(json.dumps(pack), encoding="utf-8")
    return folder


@pytest.fixture
def sources(tmp_path: Path) -> list[Path]:
    folder = tmp_path / "sources"
    (folder / "libslirp").mkdir(parents=True)
    (folder / "libslirp" / "glib-2.90.3.tar.xz").write_bytes(b"glib")
    (tmp_path / "patches.txt").write_bytes(b"how to build")
    return [folder, tmp_path / "patches.txt"]


@pytest.fixture
def assets(tmp_path: Path, sources: list[Path]) -> Path:
    """An unsigned release of a runtime pack and an image, its large file in parts."""
    out = tmp_path / "assets"
    for kind in ("runtime", "image"):
        asset_catalog.make_pack(built(tmp_path / kind, kind), out, release="0.1.0", sources=sources, source=SOURCE,
                                threads=2, limit=20_000)
    return out


def signed(out: Path, **options) -> asset_signing.KeySigner:
    signer = asset_signing.rehearsal_signer()
    asset_catalog.make_catalog(out, release="0.1.0", channel="dev", signer=signer,
                               trusted=[signer.public_line], **options)
    return signer


def test_the_service_s_download_code_installs_the_assets(assets: Path, tmp_path: Path):
    if not shutil.which("cargo"):
        pytest.skip("needs Cargo")
    signer = signed(assets)
    target = tmp_path / "installed"
    assert asset_check.install(assets, target, [signer.public_line]) == [
        "image android-17-x86_64-none 2026.12.15: installed", "runtime runtime-windows-x86_64 0.2.8: installed"]
    for folder, files in ((target / "runtime-packs/0.2.8", RUNTIME), (target / "images/android-17-x86_64-none", IMAGE)):
        for name, (_, data) in files.items():
            assert (folder / name).read_bytes() == data, name
        assert (folder / "pack.json").is_file()
    stranger = asset_signing.rehearsal_signer().public_line
    with pytest.raises(SystemExit, match="not of a trusted key"):
        asset_check.install(assets, tmp_path / "refused", [stranger])


def test_files_are_compressed_split_or_left_as_they_are(assets: Path):
    pack = json.loads((assets / "android-17-x86_64-none-2026.12.15.pack.json").read_text(encoding="utf-8"))
    entries = {entry["path"]: entry for entry in pack["files"]}
    assert pack["luz_pack"] == "1.3"
    assert (entries["kernel"]["compression"], entries["kernel"]["url"]) == (
        "zstd", "android-17-x86_64-none-2026.12.15.kernel.zst")
    disk = entries["img/super.img"]
    parts = disk["download"]["parts"]
    assert [part["url"] for part in parts] == [f"{disk['url']}.{n:03}" for n in range(1, len(parts) + 1)]
    assert all(part["size_bytes"] <= 20_000 for part in parts) and len(parts) >= 3
    joined = b"".join((assets / part["url"]).read_bytes() for part in parts)
    assert hashlib.sha256(joined).hexdigest() == disk["download"]["sha256"]
    assert zstandard.ZstdDecompressor().decompress(joined) == IMAGE["img/super.img"][1]
    assert not (assets / disk["url"]).exists()
    runtime = json.loads((assets / "runtime-windows-x86_64-0.2.8.pack.json").read_text(encoding="utf-8"))
    noise = next(entry for entry in runtime["files"] if entry["path"] == "luz-net.exe")
    assert "compression" not in noise, "noise does not shrink"
    assert [part["size_bytes"] for part in noise["download"]["parts"]] == [20_000, 20_000, 10_000]


def test_one_part_size_exactly_is_one_asset(tmp_path: Path):
    writer = asset_files.AssetWriter(tmp_path, "a", 10)
    writer.write(b"0123456789")
    assert "parts" not in writer.finish()
    writer = asset_files.AssetWriter(tmp_path, "b", 10)
    writer.write(b"0123456789" * 2)
    assert [part["size_bytes"] for part in writer.finish()["parts"]] == [10, 10]
    assert sorted(path.name for path in tmp_path.iterdir()) == ["a", "b.001", "b.002"]


def test_copyleft_parts_name_the_sources_published_with_them(assets: Path, tmp_path: Path):
    name = "runtime-windows-x86_64-0.2.8.sources.tar.zst"
    pack = json.loads((assets / "runtime-windows-x86_64-0.2.8.pack.json").read_text(encoding="utf-8"))
    assert pack["licenses"][1]["sources_url"] == f"{SOURCE}/download/v0.1.0/{name}"
    assert "sources_url" not in pack["licenses"][0]
    plain = zstandard.ZstdDecompressor().stream_reader(io.BytesIO((assets / name).read_bytes())).read()
    with tarfile.open(fileobj=io.BytesIO(plain)) as archive:
        assert archive.getnames() == ["patches.txt", "sources/libslirp/glib-2.90.3.tar.xz"]
    with pytest.raises(SystemExit, match="no source files"):
        asset_files.source_files([tmp_path / "missing"])
    with pytest.raises(SystemExit, match="must carry the sources of: GLib"):
        asset_catalog.make_pack(built(tmp_path / "again", "runtime"), tmp_path / "none", release="0.1.0")
    with pytest.raises(SystemExit, match="not in release 0.2.0"):
        asset_catalog.make_catalog(assets, release="0.2.0", channel="dev", signer=asset_signing.rehearsal_signer(),
                                   trusted=["any"])


def test_a_file_the_manifest_does_not_name_is_refused(tmp_path: Path, sources: list[Path]):
    folder = built(tmp_path / "pack", "runtime")
    (folder / "crosvm.exe").write_bytes(b"another build")
    with pytest.raises(SystemExit, match="not the file its pack.json names"):
        asset_catalog.make_pack(folder, tmp_path / "out", release="0.1.0", sources=sources)


@pytest.mark.parametrize("name, text", [("crosvm.exe", str(Path.home() / "src" / "lib.rs")),
                                        ("kernel", f"6.12.74-luzarix (root@{platform.node()}) #2 SMP")])
def test_a_pack_that_names_this_computer_is_refused(tmp_path: Path, monkeypatch, name: str, text: str):
    pack = tmp_path / "pack"
    pack.mkdir()
    (pack / name).write_bytes(b"MZ " + text.encode() + b"\0")
    monkeypatch.setattr(sys, "argv", ["make_assets.py", "pack", str(pack), "--release", "0.1.0",
                                      "--out", str(tmp_path / "out")])
    with pytest.raises(SystemExit, match="not fit for a release"):
        make_assets.main()
    assert not (tmp_path / "out").exists()


def test_the_catalog_covers_the_folder_and_nothing_else(assets: Path):
    signed(assets)
    catalog = json.loads((assets / "catalog.json").read_text(encoding="utf-8"))
    assert (catalog["release"], catalog["channel"]) == ("0.1.0", "dev")
    image, runtime = catalog["items"]
    assert (image["android"], image["requires"]) == (
        {"version": "17", "api_level": 37, "variant": "none"}, {"runtime": "0.1.0"})
    assert runtime["size_bytes"] == sum(len(data) for _, data in RUNTIME.values())
    assert runtime["download_bytes"] < runtime["size_bytes"]
    assert image["manifest_sha256"] == hashlib.sha256((assets / image["manifest"]).read_bytes()).hexdigest()
    (assets / "notes.txt").write_bytes(b"x")
    with pytest.raises(SystemExit, match="not named by a manifest: notes.txt"):
        signed(assets)
    (assets / "notes.txt").unlink()
    part = next(assets.glob("*super.img.zst.002"))
    part.write_bytes(part.read_bytes()[:-1] + b"!")
    with pytest.raises(SystemExit, match="super.img.zst.002: missing or not the asset"):
        signed(assets)


def test_only_a_trusted_key_makes_a_release(assets: Path):
    signer = signed(assets)
    trusted = [signer.public_line]
    names = [path.name for path in asset_catalog.upload_list(assets, trusted)]
    assert "catalog.json.minisig" in names and "android-17-x86_64-none-2026.12.15.pack.json.minisig" in names
    other = asset_signing.rehearsal_signer()
    with pytest.raises(SystemExit, match="not one the service trusts"):
        asset_catalog.make_catalog(assets, release="0.1.0", channel="dev", signer=other, trusted=trusted)
    assert not list(assets.glob("*.minisig"))
    with pytest.raises(SystemExit, match="not signed"):
        asset_catalog.upload_list(assets, trusted)


def test_a_rehearsal_is_never_uploaded(assets: Path):
    signer = signed(assets, rehearsal=True)
    with pytest.raises(SystemExit, match="is a rehearsal"):
        asset_catalog.upload_list(assets, [signer.public_line])


def test_no_release_without_a_real_key(assets: Path, tmp_path: Path, monkeypatch):
    keys = tmp_path / "sign.rs"
    keys.write_text("pub const PROJECT_KEYS: &[&str] = &[];", encoding="utf-8")
    with pytest.raises(SystemExit, match="trusts no release key yet"):
        asset_signing.release_keys(keys)
    signer = asset_signing.rehearsal_signer()
    keys.write_text(f'pub const PROJECT_KEYS: &[&str] = &[\n    "{signer.public_line}",\n];', encoding="utf-8")
    assert asset_signing.release_keys(keys) == [signer.public_line]
    assert isinstance(asset_signing.project_keys(), list), "the service's own file reads"
    monkeypatch.delenv(asset_signing.KEY_VARIABLE, raising=False)
    monkeypatch.setattr(asset_signing, "release_keys", lambda: [signer.public_line])
    monkeypatch.setattr(sys, "argv", ["make_assets.py", "catalog", "--release", "0.1.0", "--out", str(assets)])
    with pytest.raises(SystemExit, match="no signing key"):
        make_assets.main()


def test_the_key_comes_from_the_environment_in_any_usual_form(monkeypatch):
    key = asset_signing.rehearsal_signer().key
    private = serialization.PrivateFormat
    forms = [key.private_bytes(serialization.Encoding.Raw, private.Raw, serialization.NoEncryption()),
             key.private_bytes(serialization.Encoding.DER, private.PKCS8, serialization.NoEncryption())]
    pem = key.private_bytes(serialization.Encoding.PEM, private.PKCS8, serialization.NoEncryption()).decode()
    for value in [*(base64.b64encode(form).decode() for form in forms), pem, pem.replace("\n", "\\n")]:
        monkeypatch.setenv(asset_signing.KEY_VARIABLE, value)
        assert asset_signing.environment_signer().public_line == asset_signing.public_line(key.public_key())
    for value in ("not a key", base64.b64encode(b"short").decode()):
        monkeypatch.setenv(asset_signing.KEY_VARIABLE, value)
        with pytest.raises(SystemExit, match="is not an Ed25519 private key") as refusal:
            asset_signing.environment_signer()
        assert value not in str(refusal.value)


def test_the_key_comes_from_a_file_outside_the_repository(tmp_path: Path):
    key = asset_signing.rehearsal_signer().key
    file = tmp_path / "release.pem"
    file.write_bytes(key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
                                       serialization.NoEncryption()))
    assert asset_signing.file_signer(file).public_line == asset_signing.public_line(key.public_key())
    for wrong, words in ((tmp_path / "absent.pem", "FileNotFoundError"),
                         (asset_signing.TRUSTED, "no place in the repository")):
        with pytest.raises(SystemExit, match=words):
            asset_signing.file_signer(wrong)


def test_the_public_half_as_the_service_holds_it(monkeypatch, capsys):
    key = asset_signing.rehearsal_signer().key.public_key()
    public, encoding = serialization.PublicFormat, serialization.Encoding
    forms = [base64.b64encode(key.public_bytes(encoding.Raw, public.Raw)).decode(),
             base64.b64encode(key.public_bytes(encoding.DER, public.SubjectPublicKeyInfo)).decode(),
             key.public_bytes(encoding.PEM, public.SubjectPublicKeyInfo).decode()]
    for form in forms:
        monkeypatch.setattr(sys, "argv", ["make_assets.py", "key", form])
        make_assets.main()
        assert capsys.readouterr().out.strip() == asset_signing.public_line(key)
    for form in ("not a key", base64.b64encode(b"short").decode()):
        with pytest.raises(SystemExit, match="not an Ed25519 public key"):
            asset_signing.public_key(form)


def test_a_signing_program(tmp_path: Path):
    document = tmp_path / "a document.json"
    document.write_bytes(b"{}")
    program = f'"{Path(sys.executable).as_posix()}" -c "import sys,pathlib; pathlib.Path(sys.argv[1]+\'.minisig\').touch()"'
    asset_signing.CommandSigner(program + ' "{file}"').sign(document)
    assert asset_signing.signature_path(document).is_file()
    with pytest.raises(SystemExit, match="did not sign"):
        asset_signing.CommandSigner(f'"{Path(sys.executable).as_posix()}" -c "raise SystemExit(1)" {{file}}').sign(document)
    with pytest.raises(SystemExit, match="needs {file}"):
        asset_signing.CommandSigner("minisign -S")


def test_levels_the_service_cannot_decode_are_refused(tmp_path: Path):
    with pytest.raises(SystemExit, match="1 to 19"):
        asset_files.compressor(22, 1, 1000)
