# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Writes the pack manifest of a built image folder (`docs/packs.md`, `docs/pack.schema.json`).

    python pack_manifest.py IMAGE_DIR --version 2026.12.1 --base-url https://HOST/emulator [--out FILE]

Every file of the image folder (kernel, the two ramdisks the runtime joins into the initramfs, the
boot configuration, `img/*`) gets its role, size and SHA-256; the Android build comes from the source
image's Cuttlefish build (`SOURCE_BUILD`); `signed_with` names the key the image is signed with — the
vault's key pair `luzarix-emulator.signing.avb` for an image built with the own key (IMAGE.json `own_key`),
the public AOSP test key otherwise. An image with the own kernel (IMAGE.json `kernel`) names the exact revisions
of its sources (`rom/kernel/sources.json`) in the GPL entry; everything else that comes with a duty to publish its source
is listed in `copyleft.json`. URLs are `<base-url>/<id>/<version>/<path>`
(the hosting is the owner's decision). Writes `pack.json` into IMAGE_DIR unless `--out`.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

LUZ_PACK = "1.1"
BOARD = {"major": 1, "minor_min": 1, "minor_max": 1}        # docs/board.md: lvb 1.1
REQUIRES_RUNTIME = "0.1.0"
SOURCE_BUILD = {"version": "17", "api_level": 37, "variant": "none",
                "source": {"branch": "aosp-android-latest-release", "target": "aosp_cf_x86_64_only_phone-userdebug",
                           "build_id": "16968706"}}
TEST_KEY = "aosp.testkey-rsa4096"
# An image built with an own key (IMAGE.json own_key): the name of the key pair it is signed with.
OWN_KEY = "luzarix-emulator.signing.avb"
ROLES = {"kernel": "kernel", "vendor_ramdisk": "initramfs", "generic_ramdisk": "initramfs",
         "img/super.img": "super", "img/userdata.img": "userdata"}
LICENSES = [
    {"spdx": "Apache-2.0", "components": ["AOSP platform (Cuttlefish build 16968706)", "luzarix-agent",
                                         "luzarix-binfmt-arm64", "Digitalis native bridge"]},
    {"spdx": "GPL-2.0-only", "components": ["Linux kernel (GKI android16-6.12)"],
     "sources_url": "https://android.googlesource.com/kernel/common/"},
]
KERNEL_SOURCES = Path(__file__).resolve().parents[1] / "kernel" / "sources.json"
COPYLEFT = Path(__file__).with_name("copyleft.json")
SKIP = {"IMAGE.json", "pack.json"}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as src:
        for block in iter(lambda: src.read(4 * 1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def role(rel: str) -> str:
    if rel in ROLES:
        return ROLES[rel]
    if rel.startswith("img/vbmeta"):
        return "vbmeta"
    return "other"


def features(built: dict) -> dict:
    """`android.features` (luz_pack 1.1) from the build report: what the image's own software supports."""
    return {"features": built["features"]} if built.get("features") else {}


def copyleft() -> list[dict]:
    """The parts of the source image under GPL, LGPL, MPL or EPL, each with the revision it was built from."""
    listed = json.loads(COPYLEFT.read_text(encoding="utf-8"))
    entries = []
    for archive in listed["archives"]:
        project, revision, path = archive["project"], archive["revision"], archive["path"]
        entries.append({"spdx": archive["spdx"], "components": [f"{project}{'/' if path else ''}{path} {revision}"],
                        "sources_url": f"{archive.get('base', listed['base'])}{project}/+/{revision}/{path}"})
    return entries


def licenses(built: dict) -> list[dict]:
    """The licences of the image; with the own kernel the GPL entry names its build and every source revision."""
    return [*platform_licenses(built), *copyleft(), *app_licenses(built)]


def app_licenses(built: dict) -> list[dict]:
    """The apps of a device (`rom/packages/luzarix-look`), each with the revision its source is at."""
    return [{"spdx": app["spdx"], "components": [f"{app['name']} {app['version']} ({app['package']})"],
             "sources_url": app["source"]} for app in built.get("look", []) if "source" in app]


def platform_licenses(built: dict) -> list[dict]:
    if "kernel" not in built:
        return LICENSES
    sources = json.loads(KERNEL_SOURCES.read_text(encoding="utf-8"))
    code = [archive for archive in sources["archives"] if "prebuilts" not in archive["project"]]
    common = next(archive for archive in code if archive["project"] == "kernel/common")
    components = [f"Linux kernel {built['kernel']['release']} and its modules (configuration: rom/kernel)"]
    components += [f"{archive['project']} {archive['revision']}" for archive in code]
    return [LICENSES[0], {"spdx": "GPL-2.0-only", "components": components,
                          "sources_url": f"{sources['base']}{common['project']}/+/{common['revision']}"}]


def manifest(image_dir: Path, version: str, base_url: str, signed_with: str | None = None) -> dict:
    pack_id = f"android-{SOURCE_BUILD['version']}-x86_64-{SOURCE_BUILD['variant']}"
    files = []
    for path in sorted(p for p in image_dir.rglob("*") if p.is_file()):
        rel = path.relative_to(image_dir).as_posix()
        if rel in SKIP:
            continue
        files.append({"path": rel, "role": role(rel), "url": f"{base_url.rstrip('/')}/{pack_id}/{version}/{rel}",
                      "sha256": sha256(path), "size_bytes": path.stat().st_size})
    built = {}
    try:
        built = json.loads((image_dir / "IMAGE.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        pass
    if signed_with is None:
        own = built.get("own_key") and built.get("key_sha1")
        signed_with = OWN_KEY if own else TEST_KEY
    description = "Android 17 x86_64 on the Luzarix board, no Google services"
    if built.get("built"):
        description += f"; built {built['built']}"
    return {"luz_pack": LUZ_PACK, "id": pack_id, "kind": "image", "version": version, "description": description,
            "platform": {"arch": "x86_64"}, "lvb": dict(BOARD), "requires": {"runtime": REQUIRES_RUNTIME},
            "android": {**SOURCE_BUILD, "signed_with": signed_with, **features(built)}, "files": files,
            "licenses": licenses(built)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("image_dir", type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if not args.base_url.startswith("https://"):
        print("--base-url must be https", file=sys.stderr)
        return 2
    data = manifest(args.image_dir, args.version, args.base_url)
    out = args.out or args.image_dir / "pack.json"
    out.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    print(f"{out}: {len(data['files'])} files, {sum(f['size_bytes'] for f in data['files'])} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
