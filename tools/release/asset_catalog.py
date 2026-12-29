# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""The signed documents of a release (ADR 0028, `docs/packs.md`): a pack's released manifest and `catalog.json`."""

from __future__ import annotations

import hashlib
import json
import re
from datetime import date
from pathlib import Path

from jsonschema import Draft202012Validator

import asset_files
import asset_signing

REPO = Path(__file__).resolve().parents[2]
DOCS = REPO / "docs"
SOURCE_SETTING = REPO / "vmm" / "crates" / "service" / "luz-library" / "src" / "downloads.rs"
PACK_FORMAT, CATALOG_FORMAT = "1.3", "1.0"
MANIFEST_SUFFIX = ".pack.json"
SOURCES_SUFFIX = ".sources.tar.zst"
CATALOG = "catalog.json"
# The public key of a rehearsal: a folder with it is never uploaded.
REHEARSAL = "REHEARSAL.pub"


def default_source() -> str:
    """The release downloads the service reads by default (`DEFAULT_SOURCE`)."""
    found = re.search(r'DEFAULT_SOURCE: &str = "([^"]+)"', SOURCE_SETTING.read_text(encoding="utf-8"))
    if not found:
        raise SystemExit(f"{SOURCE_SETTING.name}: no DEFAULT_SOURCE")
    return found.group(1)


def write_json(path: Path, document: dict) -> None:
    path.write_bytes((json.dumps(document, indent=2, ensure_ascii=False) + "\n").encode())


def sha256(path: Path) -> str:
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def check(document: dict, schema: str, name: str) -> None:
    validator = Draft202012Validator(json.loads((DOCS / schema).read_text(encoding="utf-8")))
    errors = [f"{'/'.join(map(str, e.absolute_path)) or '.'}: {e.message}" for e in validator.iter_errors(document)]
    if errors:
        raise SystemExit(f"{name} does not match {schema}:\n  " + "\n  ".join(errors[:10]))


def licences(pack: dict, sources_url: str | None) -> list[dict]:
    """The pack's licences; every GPL and LGPL entry names the sources published with this release."""
    copyleft = [", ".join(entry["components"]) for entry in pack["licenses"] if "GPL" in entry["spdx"]]
    if copyleft and not sources_url:
        raise SystemExit(f"{pack['id']}: --sources is needed, the release must carry the sources of: {'; '.join(copyleft)}")
    return [{**entry, "sources_url": sources_url} if "GPL" in entry["spdx"] else entry for entry in pack["licenses"]]


def make_pack(folder: Path, out: Path, *, release: str, sources: list[Path] | None = None,
              source: str | None = None, level: int = asset_files.LEVEL, threads: int | None = None, limit: int = asset_files.PART_LIMIT) -> Path:
    """Turns the built pack `folder` (its `pack.json` and files) into release assets in `out`; the released manifest."""
    pack = json.loads((folder / "pack.json").read_text(encoding="utf-8"))
    stem = f"{pack['id']}-{pack['version']}"
    out.mkdir(parents=True, exist_ok=True)
    names = [f"{stem}.{entry['path'].replace('/', '_')}" for entry in pack["files"]]
    if len(set(names)) != len(names):
        raise SystemExit(f"{stem}: two files get the same asset name")
    sources_url = None
    if sources:
        archive = asset_files.publish_sources(sources, stem + SOURCES_SUFFIX, out, level=level, threads=threads)
        sources_url = f"{(source or default_source()).rstrip('/')}/download/v{release}/{archive.name}"
    licenses = licences(pack, sources_url)
    files = []
    for entry, name in zip(pack["files"], names):
        released, assets = asset_files.publish(folder / entry["path"], entry, name, out, level=level, threads=threads,
                                               limit=limit)
        files.append(released)
        print(f"{assets[0].name}{f' and {len(assets) - 1} more' if assets[1:] else ''}: "
              f"{entry['size_bytes']} -> {download_bytes(released)} bytes")
    manifest = {**pack, "luz_pack": PACK_FORMAT, "files": files, "licenses": licenses}
    manifest.pop("$schema", None)
    check(manifest, "pack.schema.json", stem)
    path = out / (stem + MANIFEST_SUFFIX)
    write_json(path, manifest)
    return path


def download_bytes(entry: dict) -> int:
    return entry.get("download", entry)["size_bytes"]


def assets_of(manifest: dict) -> dict[str, dict]:
    """Every asset a manifest names with its `sha256` and `size_bytes`; the sources without."""
    named: dict[str, dict] = {}
    for entry in manifest["files"]:
        download = entry.get("download", entry)
        for part in download.get("parts") or [{**download, "url": entry["url"]}]:
            named[part["url"]] = part
    for licence in manifest["licenses"]:
        if "GPL" in licence["spdx"]:
            named[licence["sources_url"].rsplit("/", 1)[-1]] = {}
    return named


def catalog_item(manifest: dict, path: Path) -> dict:
    kept = {key: manifest[key] for key in ("kind", "id", "version", "description", "platform") if key in manifest}
    if "android" in manifest:
        kept["android"] = {key: manifest["android"][key] for key in ("version", "api_level", "variant")}
    if "requires" in manifest:
        kept["requires"] = manifest["requires"]
    return {**kept, "manifest": path.name, "manifest_sha256": sha256(path),
            "size_bytes": sum(entry["size_bytes"] for entry in manifest["files"]),
            "download_bytes": sum(download_bytes(entry) for entry in manifest["files"])}


def check_folder(out: Path) -> dict[Path, dict]:
    """The manifests in `out`, every asset they name present and unchanged, nothing else in the folder."""
    manifests = {path: json.loads(path.read_text(encoding="utf-8")) for path in sorted(out.glob("*" + MANIFEST_SUFFIX))}
    if not manifests:
        raise SystemExit(f"{out}: no pack; run `make_assets.py pack` first")
    known = {CATALOG, REHEARSAL}
    for path, manifest in manifests.items():
        check(manifest, "pack.schema.json", path.name)
        for name, asset in assets_of(manifest).items():
            file = out / name
            if not file.is_file() or asset and (file.stat().st_size, sha256(file)) != (asset["size_bytes"],
                                                                                        asset["sha256"]):
                raise SystemExit(f"{name}: missing or not the asset {path.name} names")
            known.add(name)
        known.add(path.name)
    strangers = [p.name for p in sorted(out.iterdir()) if p.name.removesuffix(asset_signing.SUFFIX) not in known]
    if strangers:
        raise SystemExit(f"{out}: not named by a manifest: {', '.join(strangers)}")
    return manifests


def make_catalog(out: Path, *, release: str, channel: str, signer: asset_signing.Signer, trusted: list[str],
                 rehearsal: bool = False) -> Path:
    """Writes `catalog.json` over the packs in `out` and signs it and every manifest; `trusted` must accept them."""
    manifests = check_folder(out)
    for manifest in manifests.values():
        for url in (licence.get("sources_url", "") for licence in manifest["licenses"] if "GPL" in licence["spdx"]):
            if f"/download/v{release}/" not in url:
                raise SystemExit(f"{manifest['id']}: its sources are not in release {release}: {url}")
    for stale in [out / REHEARSAL, *out.glob("*" + asset_signing.SUFFIX)]:
        stale.unlink(missing_ok=True)
    path = out / CATALOG
    catalog = {"luz_catalog": CATALOG_FORMAT, "release": release, "channel": channel,
               "published": date.today().isoformat(),
               "items": [catalog_item(manifest, file) for file, manifest in manifests.items()]}
    check(catalog, "catalog.schema.json", CATALOG)
    write_json(path, catalog)
    for document in [*manifests, path]:
        signer.sign(document)
        signature = asset_signing.signature_path(document)
        if not asset_signing.verified(document.read_bytes(), signature.read_text(encoding="utf-8"), trusted):
            for made in out.glob("*" + asset_signing.SUFFIX):
                made.unlink()
            raise SystemExit("the signing key is not one the service trusts (PROJECT_KEYS); the signatures are deleted")
    if rehearsal:
        (out / REHEARSAL).write_bytes((trusted[0] + "\n").encode())
    return path


def upload_list(out: Path, trusted: list[str]) -> list[Path]:
    """The files to upload: a complete, signed release."""
    if (out / REHEARSAL).exists():
        raise SystemExit(f"{out} is a rehearsal: never upload it")
    documents = [*check_folder(out), out / CATALOG]
    for document in documents:
        signature = asset_signing.signature_path(document)
        if not (document.is_file() and signature.is_file() and
                asset_signing.verified(document.read_bytes(), signature.read_text(encoding="utf-8"), trusted)):
            raise SystemExit(f"{document.name}: not signed; run `make_assets.py catalog`")
    return sorted(out.iterdir())
