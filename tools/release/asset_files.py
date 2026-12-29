# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""One file of a pack as release assets (ADR 0028, `docs/packs.md`): zstd, parts below GitHub's limit, SHA-256.

A file is compressed unless that saves nothing; what is above 1.9 GiB is split while it is written, so nothing is
stored twice. The result is the file's entry of the released manifest (`luz_pack` 1.2).
"""

from __future__ import annotations

import hashlib
import io
import os
import tarfile
from pathlib import Path
from typing import BinaryIO

import zstandard

# 1.9 GiB: GitHub takes assets under 2 GiB (`docs/pack.schema.json` states the same maximum).
PART_LIMIT = 2_040_109_465
# Higher levels need windows above what the service's decoder accepts.
LEVEL = 19
HIGHEST_LEVEL = 19
# A file that shrinks by less is published as it is: the service then only downloads it.
WORTHWHILE = 0.98
BLOCK = 4 * 1024 * 1024


class AssetWriter(io.RawIOBase):
    """Writes the asset `name` into `folder`, hashed; from `limit` on as parts `name.001`, `name.002`, …"""

    def __init__(self, folder: Path, name: str, limit: int = PART_LIMIT):
        super().__init__()
        self.folder, self.name, self.limit = folder, name, limit
        self.whole, self.size = hashlib.sha256(), 0
        self.parts: list[dict] = []
        self.paths: list[Path] = []
        self._open(name)

    def _open(self, name: str) -> None:
        self.paths.append(self.folder / name)
        self.out = self.paths[-1].open("wb")
        self.part, self.part_size = hashlib.sha256(), 0

    def _end_part(self) -> None:
        self.out.close()
        self.parts.append({"url": self.paths[-1].name, "sha256": self.part.hexdigest(), "size_bytes": self.part_size})

    def writable(self) -> bool:
        return True

    def write(self, data) -> int:
        view = memoryview(data)
        written = len(view)
        while len(view):
            if self.part_size == self.limit:
                if len(self.paths) == 1:            # the first part gets its number once there is a second one
                    self.out.close()
                    self.paths[0] = self.paths[0].replace(self.folder / f"{self.name}.001")
                self._end_part()
                self._open(f"{self.name}.{len(self.parts) + 1:03}")
            piece = view[: self.limit - self.part_size]
            self.out.write(piece)
            self.part.update(piece)
            self.whole.update(piece)
            self.part_size += len(piece)
            self.size += len(piece)
            view = view[len(piece):]
        return written

    def finish(self) -> dict:
        """The manifest's `download` of what was written."""
        self._end_part()
        download = {"sha256": self.whole.hexdigest(), "size_bytes": self.size}
        return {**download, "parts": self.parts} if len(self.parts) > 1 else download

    def discard(self) -> None:
        self.out.close()
        for path in self.paths:
            path.unlink(missing_ok=True)


class HashingReader:
    """Hashes what is read."""

    def __init__(self, source: BinaryIO):
        self.source, self.digest, self.size = source, hashlib.sha256(), 0

    def read(self, size: int = -1) -> bytes:
        data = self.source.read(size)
        self.digest.update(data)
        self.size += len(data)
        return data


def workers(threads: int | None) -> int:
    """All processors but one, unless told otherwise. The output does not depend on the number."""
    return threads or max((os.cpu_count() or 2) - 1, 1)


def compressor(level: int, threads: int | None, size: int) -> zstandard.ZstdCompressor:
    if not 1 <= level <= HIGHEST_LEVEL:
        raise SystemExit(f"--level is 1 to {HIGHEST_LEVEL}: the service does not decode larger windows")
    parameters = zstandard.ZstdCompressionParameters.from_level(
        level, source_size=size, threads=workers(threads), write_checksum=True)
    return zstandard.ZstdCompressor(compression_params=parameters)


def copy(source: Path, writer: AssetWriter, level: int | None, threads: int | None) -> HashingReader:
    """`source` into `writer`, compressed when `level` is given; what was read."""
    size = source.stat().st_size
    with source.open("rb") as file:
        reader = HashingReader(file)
        if level is None:
            while data := reader.read(BLOCK):
                writer.write(data)
        else:
            compressor(level, threads, size).copy_stream(reader, writer, size=size, read_size=BLOCK)
    return reader


def publish(source: Path, entry: dict, name: str, out: Path, *, level: int = LEVEL, threads: int | None = None,
            limit: int = PART_LIMIT) -> tuple[dict, list[Path]]:
    """Writes `source` as assets `name…` into `out`; the entry of the released manifest and the assets.

    `entry` is the file's entry in the built pack's manifest: the file must be the one it names."""
    size = entry["size_bytes"]
    writer = AssetWriter(out, f"{name}.zst", limit)
    reader = copy(source, writer, level, threads)
    if reader.digest.hexdigest() != entry["sha256"] or reader.size != size:
        writer.discard()
        raise SystemExit(f"{source}: not the file its pack.json names; build the manifest again")
    released = {"path": entry["path"], "role": entry["role"], "sha256": entry["sha256"], "size_bytes": size}
    if writer.size < size * WORTHWHILE:
        return {**released, "url": f"{name}.zst", "compression": "zstd", "download": writer.finish()}, writer.paths
    writer.discard()
    writer = AssetWriter(out, name, limit)
    copy(source, writer, None, None)
    download = writer.finish()
    released["url"] = name
    return ({**released, "download": download} if "parts" in download else released), writer.paths


def source_files(sources: list[Path]) -> dict[str, Path]:
    """Every file of `sources` by its name in the archive: a file under its own name, a folder's files under it."""
    found = {}
    for source in sources:
        files = [source] if source.is_file() else [path for path in source.rglob("*") if path.is_file()]
        files = [path for path in files if "__pycache__" not in path.parts]
        if not files:
            raise SystemExit(f"{source}: no source files")
        for path in files:
            name = path.relative_to(source.parent).as_posix()
            if name in found:
                raise SystemExit(f"two sources are named {name}")
            found[name] = path
    return dict(sorted(found.items()))


def publish_sources(sources: list[Path], name: str, out: Path, *, level: int = LEVEL,
                    threads: int | None = None) -> Path:
    """The files and folders `sources` as one `name` (`….tar.zst`), the same bytes for the same files."""
    files = source_files([source.resolve() for source in sources])
    writer = AssetWriter(out, name)
    parameters = zstandard.ZstdCompressionParameters.from_level(level, threads=workers(threads), write_checksum=True)
    with zstandard.ZstdCompressor(compression_params=parameters).stream_writer(writer, closefd=False) as packed:
        with tarfile.open(fileobj=packed, mode="w|", format=tarfile.PAX_FORMAT) as archive:
            for inside, path in files.items():
                info = tarfile.TarInfo(inside)
                info.size, info.mode = path.stat().st_size, 0o644
                with path.open("rb") as file:
                    archive.addfile(info, file)
    if "parts" in writer.finish():
        writer.discard()
        raise SystemExit(f"{name}: the sources are above 1.9 GiB; leave out what is not a source (toolchains)")
    return writer.paths[0]
