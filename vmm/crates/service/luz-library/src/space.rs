// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Room on the disk: whether a folder's volume has enough, and what a disk image really takes.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

const MIB: usize = 1024 * 1024;

/// Fails when the volume of `folder` has no room for `bytes`: a file of that size is reserved for a moment. Volumes
/// that give a file its room only when it is written (macOS) always pass.
pub fn check(folder: &Path, bytes: u64) -> io::Result<()> {
    let path = folder.join(format!(".room-{}", std::process::id()));
    let reserved = File::create(&path).and_then(|file| file.set_len(bytes));
    fs::remove_file(&path)?;
    reserved
}

/// Bytes of `file` outside its holes, in whole mebibytes: what a sparse copy of it writes.
pub fn used(file: &Path) -> io::Result<u64> {
    let mut source = File::open(file)?;
    let mut block = Vec::with_capacity(MIB);
    let mut used = 0;
    loop {
        block.clear();
        (&mut source).take(MIB as u64).read_to_end(&mut block)?;
        if block.is_empty() {
            return Ok(used);
        }
        if block.iter().any(|byte| *byte != 0) {
            used += block.len() as u64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_and_what_a_disk_takes() {
        let folder = std::env::temp_dir().join(format!("luz-space-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        check(&folder, 1 << 20).unwrap();
        #[cfg(windows)]
        assert!(check(&folder, 1 << 50).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        let disk = folder.join("disk.img");
        let mut data = vec![0u8; 3 * MIB + 10];
        data[MIB + 5] = 7;
        data[3 * MIB] = 1;
        fs::write(&disk, data).unwrap();
        assert_eq!(used(&disk).unwrap(), MIB as u64 + 10);
        assert!(check(&folder.join("missing"), 1).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
