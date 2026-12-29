# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Copies logical partitions out of a super image (raw or sparse).

Usage: python3 lp_extract.py SUPER OUT_DIR [PARTITION ...]   (default: every non-empty partition)
Prints one line per partition: name, size, output path.
"""

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from luzrom import lp, sparse  # noqa: E402


def main() -> int:
    source, out = Path(sys.argv[1]), Path(sys.argv[2])
    wanted = set(sys.argv[3:])
    out.mkdir(parents=True, exist_ok=True)
    raw = source
    scratch = None
    if sparse.is_sparse(source):
        scratch = tempfile.NamedTemporaryFile(dir=out, suffix=".raw", delete=False)
        scratch.close()
        raw = Path(scratch.name)
        sparse.unsparse(source, raw)
    try:
        with raw.open("rb") as src:
            metadata = lp.read_metadata(src)
            for partition in metadata.partitions:
                if not partition.extents or (wanted and partition.name not in wanted):
                    continue
                target = out / f"{partition.name}.img"
                with target.open("wb") as dst:
                    size = lp.extract(src, partition, dst)
                print(partition.name, size, target)
    finally:
        if scratch is not None:
            raw.unlink()
    return 0


if __name__ == "__main__":
    sys.exit(main())
