# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Turns built runtime packs and images into the assets of a GitHub release (ADR 0028, `docs/packs.md`).

    python make_assets.py pack PACK_FOLDER --release 0.1.0 --out ASSETS [--sources PATH...]   # per pack or image
    python make_assets.py catalog --release 0.1.0 --channel dev --out ASSETS                 # catalog, signatures
    python make_assets.py check --out ASSETS                                                 # installs them, locally
    python make_assets.py list --out ASSETS                                                  # the files to upload
    python make_assets.py key PUBLIC_KEY                                  # a public key as PROJECT_KEYS holds it

PACK_FOLDER is what `host/runtime/tools/build_pack.py` or `rom/pipeline/pack_manifest.py` wrote: the files and their
`pack.json`; one that names folders or the name of this computer is refused. `--sources` names the source archives and folders its GPL and LGPL parts ask for; they become one asset
the manifest names. `catalog` signs with the release key in `--key-file` or LUZARIX_RELEASE_SIGNING_KEY, or with
`--sign-command "… {file}"`, and refuses a key the service does not trust; `--rehearsal` signs with a key made for the run, and `list` then refuses the
folder. `check` serves the folder on this computer and installs every pack through `luz-fetch`, as the service does.
Needs `ci/requirements.txt`; `check` needs Cargo.
"""

from __future__ import annotations

import argparse
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import asset_catalog  # noqa: E402
import asset_check  # noqa: E402
import asset_files  # noqa: E402
import asset_signing  # noqa: E402
import computer_folders  # noqa: E402


def pack(args: argparse.Namespace) -> None:
    computer_folders.scan(computer_folders.programs_in(args.folder), computer_folders.local_folders(), strict=True)
    path = asset_catalog.make_pack(args.folder, args.out, release=args.release, sources=args.sources,
                                   source=args.source, level=args.level, threads=args.threads)
    print(f"{path}: written; `catalog` signs it")


def catalog(args: argparse.Namespace) -> None:
    if args.rehearsal:
        signer = asset_signing.rehearsal_signer()
        trusted = [signer.public_line]
    else:
        trusted = asset_signing.release_keys()
        signer = (asset_signing.CommandSigner(args.sign_command) if args.sign_command
                  else asset_signing.file_signer(args.key_file) if args.key_file
                  else asset_signing.environment_signer())
    path = asset_catalog.make_catalog(args.out, release=args.release, channel=args.channel, signer=signer,
                                      trusted=trusted, rehearsal=args.rehearsal)
    print(f"{path}: signed{' for a rehearsal, never upload it' if args.rehearsal else ''}")


def check(args: argparse.Namespace) -> None:
    rehearsal = args.out / asset_catalog.REHEARSAL
    keys = [rehearsal.read_text(encoding="utf-8").strip()] if rehearsal.is_file() else asset_signing.release_keys()
    with tempfile.TemporaryDirectory(dir=args.scratch) as folder:
        for line in asset_check.install(args.out, Path(folder), keys):
            print(line)


def upload_list(args: argparse.Namespace) -> None:
    for path in asset_catalog.upload_list(args.out, asset_signing.release_keys()):
        print(path)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)

    def command(name: str, run, text: str) -> argparse.ArgumentParser:
        found = commands.add_parser(name, help=text)
        found.add_argument("--out", type=Path, required=True, help="the folder of the release's assets")
        found.set_defaults(run=run)
        return found

    one = command("pack", pack, "one built pack or image into assets")
    one.add_argument("folder", type=Path)
    one.add_argument("--release", required=True, help="the release that will carry it (0.1.0; its tag is v0.1.0)")
    one.add_argument("--sources", type=Path, nargs="+", help="source archives and folders of its GPL and LGPL parts")
    one.add_argument("--source", help="the releases' address, when it is not the service's default")
    one.add_argument("--level", type=int, default=asset_files.LEVEL, help="zstd level, 1 to 19 (default %(default)s)")
    one.add_argument("--threads", type=int, help="threads to compress with (default: all processors but one)")
    whole = command("catalog", catalog, "catalog.json over the packs, and every signature")
    whole.add_argument("--release", required=True)
    whole.add_argument("--channel", choices=("dev", "stable"), default="dev")
    signing = whole.add_mutually_exclusive_group()
    signing.add_argument("--key-file", type=Path, help="the release key, in a file outside the repository")
    signing.add_argument("--sign-command", help="a program that writes <document>.minisig for {file}")
    signing.add_argument("--rehearsal", action="store_true", help="sign with a throw-away key")
    trial = command("check", check, "install the assets through the service's own download code")
    trial.add_argument("--scratch", type=Path, help="folder with room for the installed packs (default: temporary)")
    command("list", upload_list, "the files to upload")
    key = commands.add_parser("key", help="the line for PROJECT_KEYS of the release key's public half")
    key.add_argument("public_key", help="PEM or base64")
    key.set_defaults(run=lambda args: print(asset_signing.public_line(asset_signing.public_key(args.public_key))))
    args = parser.parse_args()
    args.run(args)
    return 0


if __name__ == "__main__":
    sys.exit(main())
