// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The OS disk of a Cuttlefish image for direct boot (`rom/pipeline/luzrom/{cuttlefish_disk,diskimage}.py`): one GPT
//! disk whose partition names match the first-stage fstab (`misc`, `vbmeta*_a`, `super`, `userdata`, `metadata`)
//! and the services after it (`frp`); zero runs stay holes. Also the sparse copy of a disk (clones).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::gpt::{self, Partition};
use crate::sparse;

pub const MIB: u64 = 1024 * 1024;
const COPY_STEP: u64 = 16 * MIB;

/// Partitions of the OS disk from an unpacked `*-img-<build>.zip` folder (slot `_a` only; `userdata` and
/// `metadata` start empty: their fstab entries are `formattable`).
pub fn partitions(images: &Path, userdata_mib: u64) -> Vec<Partition> {
    let image =
        |name: &str, part: &str| Partition::from_file(part, images.join(format!("{name}.img")));
    vec![
        Partition::empty("misc", MIB),
        image("boot", "boot_a"),
        image("init_boot", "init_boot_a"),
        image("vendor_boot", "vendor_boot_a"),
        image("vbmeta", "vbmeta_a"),
        image("vbmeta_system", "vbmeta_system_a"),
        image("vbmeta_vendor_dlkm", "vbmeta_vendor_dlkm_a"),
        image("vbmeta_system_dlkm", "vbmeta_system_dlkm_a"),
        image("super", "super"),
        Partition::empty("userdata", userdata_mib * MIB),
        Partition::empty("metadata", 64 * MIB),
        // Factory reset protection block read by PersistentDataBlockService (`ro.frp.pst`); Cuttlefish keeps it on
        // its persistent disk, system_server stops without it.
        Partition::empty("frp", MIB),
    ]
}

/// Writes the OS disk of `images` to `target`; returns its size in bytes.
pub fn build_os_disk(
    images: &Path,
    target: &Path,
    userdata_mib: u64,
    seed: &str,
) -> io::Result<u64> {
    build(target, partitions(images, userdata_mib), seed)
}

/// Writes a GPT disk of `partitions` to `target`; returns its size in bytes.
pub fn build(target: &Path, mut partitions: Vec<Partition>, seed: &str) -> io::Result<u64> {
    for part in &mut partitions {
        if let (Some(source), 0) = (&part.source, part.size) {
            part.size = if sparse::is_sparse(source)? {
                sparse::raw_size(source)?
            } else {
                fs::metadata(source)?.len()
            };
        }
    }
    let size = gpt::layout(&mut partitions);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut disk = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(target)?;
    mark_sparse(&disk);
    // The size by writing the last byte: extending with `set_len` fills the gap with allocated zeros on Windows.
    disk.seek(SeekFrom::Start(size - 1))?;
    disk.write_all(&[0])?;
    for part in &partitions {
        let Some(source) = &part.source else {
            continue;
        };
        let offset = part.first_lba * gpt::SECTOR;
        if sparse::is_sparse(source)? {
            sparse::unsparse_into(source, &mut disk, offset)?;
        } else {
            copy_raw(source, &mut disk, offset)?;
        }
    }
    gpt::write_tables(&mut disk, &partitions, size, seed)?;
    Ok(size)
}

/// Copies `source` into `disk` at `offset`, seeking over all-zero steps.
fn copy_raw(source: &Path, disk: &mut File, offset: u64) -> io::Result<()> {
    disk.seek(SeekFrom::Start(offset))?;
    let mut src = File::open(source)?;
    let mut chunk = Vec::with_capacity(COPY_STEP as usize);
    loop {
        chunk.clear();
        (&mut src).take(COPY_STEP).read_to_end(&mut chunk)?;
        if chunk.is_empty() {
            return Ok(());
        }
        if chunk.iter().all(|byte| *byte == 0) {
            disk.seek(SeekFrom::Current(chunk.len() as i64))?;
        } else {
            disk.write_all(&chunk)?;
        }
    }
}

/// Copies `source` to `target`, leaving holes and zero mebibytes out; returns the bytes written.
pub fn sparse_copy(source: &Path, target: &Path) -> io::Result<u64> {
    let mut src = File::open(source)?;
    let mut dst = File::create(target)?;
    mark_sparse(&dst);
    let mut block = Vec::with_capacity(MIB as usize);
    let mut written = 0;
    // Reading the holes of a disk of 14 GB takes as long as copying what is in it.
    for range in luz_platform::file::stored_ranges(&src)? {
        src.seek(SeekFrom::Start(range.start))?;
        dst.seek(SeekFrom::Start(range.start))?;
        let mut left = range.end - range.start;
        while left > 0 {
            block.clear();
            let count = (&mut src).take(left.min(MIB)).read_to_end(&mut block)?;
            if count == 0 {
                break;
            }
            if block.iter().all(|byte| *byte == 0) {
                dst.seek(SeekFrom::Current(count as i64))?;
            } else {
                dst.write_all(&block)?;
                written += count as u64;
            }
            left -= count as u64;
        }
    }
    dst.set_len(fs::metadata(source)?.len())?;
    Ok(written)
}

/// Unwritten ranges stay unallocated on NTFS; a volume without sparse files keeps the same content at full size.
fn mark_sparse(file: &File) {
    luz_platform::file::mark_sparse(file).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_has_the_bytes_of_the_disk_and_its_holes() {
        let folder = std::env::temp_dir().join(format!("luz-copy-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (source, target) = (folder.join("from.img"), folder.join("to.img"));
        let mut disk = File::create(&source).unwrap();
        mark_sparse(&disk);
        for (at, bytes) in [(0, 5000), (3 * MIB + 77, 2 * MIB), (40 * MIB, 300)] {
            disk.seek(SeekFrom::Start(at)).unwrap();
            disk.write_all(&vec![7; bytes as usize]).unwrap();
        }
        disk.set_len(64 * MIB + 9).unwrap();
        drop(disk);
        let written = sparse_copy(&source, &target).unwrap();
        assert!(fs::read(&source).unwrap() == fs::read(&target).unwrap());
        assert!(written < 8 * MIB, "{written}");
        fs::remove_dir_all(&folder).unwrap();
    }
}
