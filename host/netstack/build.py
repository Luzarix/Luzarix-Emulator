# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds luz-net (the device's own network stack, ADR 0024) for the runtime pack, with the licence texts of
everything linked into it.

    python host/netstack/build.py --out <folder>

Needs Go (go.mod pins the toolchain; `GOTOOLCHAIN=auto` fetches it) and the module sources (`go mod download`, from
the network once). Output: `<out>/luz-net.exe`, `<out>/licenses/<module>/LICENSE…` (Go and every module the binary
links, as `go version -m` lists them) and `<out>/luz-net.json` (Go version, modules with their sums, the binary's
SHA-256, the licences) that `host/runtime/tools/build_pack.py --netstack` checks.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
LICENSE_NAMES = ("LICENSE", "LICENSE.txt", "LICENSE.md", "COPYING", "NOTICE")
# SPDX of the modules luz-net links (checked by hand against their LICENSE files when a module is added).
MODULE_SPDX = {
    "go": "BSD-3-Clause",
    "gvisor.dev/gvisor": "Apache-2.0",
    "github.com/Microsoft/go-winio": "MIT",
    "github.com/google/btree": "Apache-2.0",
    "golang.org/x/exp": "BSD-3-Clause",
    "golang.org/x/sys": "BSD-3-Clause",
    "golang.org/x/time": "BSD-3-Clause",
}


def go(*args: str) -> str:
    return subprocess.run(["go", *args], cwd=HERE, check=True, capture_output=True, text=True).stdout


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def module_dir(path: str, version: str) -> Path:
    cache = Path(go("env", "GOMODCACHE").strip())
    escaped = "".join(f"!{c.lower()}" if c.isupper() else c for c in path)   # the module cache's case encoding
    return cache / f"{escaped}@{version}"


def main(argv) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    if args.out.exists() and any(args.out.iterdir()):
        raise SystemExit(f"{args.out} is not empty")
    args.out.mkdir(parents=True, exist_ok=True)
    exe = args.out / "luz-net.exe"
    env = dict(os.environ, CGO_ENABLED="0", GOOS="windows", GOARCH="amd64")
    subprocess.run(["go", "build", "-buildvcs=false", "-trimpath", "-ldflags", "-s -w", "-o", str(exe), "."],
                   cwd=HERE, check=True, env=env)
    info = subprocess.run(["go", "version", "-m", str(exe)], check=True, capture_output=True, text=True).stdout
    go_version = info.splitlines()[0].rsplit(": ", 1)[-1].strip()   # "<path>: go1.x"
    modules = [line.split()[1:4] for line in info.splitlines() if line.strip().startswith("dep\t") or
               line.strip().startswith("dep ")]
    licenses_dir = args.out / "licenses"
    entries = []
    goroot = Path(go("env", "GOROOT").strip())
    for name, source in [("go", goroot)] + [(path, module_dir(path, version)) for path, version, _ in modules]:
        if name not in MODULE_SPDX:
            raise SystemExit(f"{name}: no SPDX in MODULE_SPDX (read its licence and add it)")
        files = [source / n for n in LICENSE_NAMES if (source / n).is_file()]
        if not files:
            raise SystemExit(f"{name}: no licence file in {source}")
        target = licenses_dir / name.replace("/", "_")
        target.mkdir(parents=True, exist_ok=True)
        for file in files:
            shutil.copy2(file, target / file.name)
        entries.append({"module": name, "spdx": MODULE_SPDX[name]})
    stamp = {
        "go": go_version,
        "modules": [{"path": path, "version": version, "sum": checksum} for path, version, checksum in modules],
        "files": [{"name": "luz-net.exe", "sha256": sha256(exe)}],
        "licenses": entries,
    }
    (args.out / "luz-net.json").write_text(json.dumps(stamp, indent=2) + "\n", encoding="utf-8")
    print(f"{exe}: {exe.stat().st_size} bytes, {len(modules)} modules, {go_version}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
