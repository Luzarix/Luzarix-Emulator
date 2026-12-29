// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Clones a stopped device's folder into a new device (stage A6): its disk, never its identity.
//!
//! The OS disk is copied sparse (zero runs stay holes). What makes a device a device of its own is not copied and
//! is generated again at the clone's first start: the Wi-Fi name and the SIM (`network.json`), the battery cell
//! (`battery.json`), the sensors' character (`sensors.json`), the place (`location.json`); the serial number
//! follows the new device id. Android's per-app IDs came with the userdata, so the clone gets the `identity-reset`
//! marker: its first boot drops them.

use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;

use crate::assemble::{IDENTITY_RESET, OS_DISK};
use crate::disk;

/// What a clone copied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CloneReport {
    pub disk_bytes: u64,
    pub written_bytes: u64,
}

pub fn clone(source: &Path, target: &Path) -> io::Result<CloneReport> {
    let disk = source.join(OS_DISK);
    if !disk.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "{} has no {OS_DISK} (start the device once first)",
                source.display()
            ),
        ));
    }
    if target.exists() && fs::read_dir(target)?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is not empty", target.display()),
        ));
    }
    fs::create_dir_all(target)?;
    let copied = disk::sparse_copy(&disk, &target.join(OS_DISK)).and_then(|written| {
        let name = source
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        fs::write(target.join(IDENTITY_RESET), format!("clone of {name}\n"))?;
        Ok(written)
    });
    match copied {
        Ok(written_bytes) => Ok(CloneReport {
            disk_bytes: fs::metadata(&disk)?.len(),
            written_bytes,
        }),
        Err(error) => {
            let _ = fs::remove_dir_all(target);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_the_disk_and_marks_the_identity_reset() {
        let root = std::env::temp_dir().join(format!("luz-clone-{}", std::process::id()));
        let (source, target) = (root.join("a"), root.join("b"));
        fs::create_dir_all(&source).unwrap();
        let mut data = vec![0u8; 3 << 20];
        data[(1 << 20) + 5] = 7;
        fs::write(source.join(OS_DISK), &data).unwrap();
        fs::write(source.join("network.json"), "{}").unwrap();
        let report = clone(&source, &target).unwrap();
        assert_eq!(report.disk_bytes, 3 << 20);
        assert_eq!(report.written_bytes, 1 << 20);
        assert_eq!(fs::read(target.join(OS_DISK)).unwrap(), data);
        assert!(target.join(IDENTITY_RESET).is_file());
        assert!(!target.join("network.json").exists());
        assert!(clone(&source, &target).is_err(), "the target is not empty");
        assert!(clone(&root.join("none"), &root.join("c")).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
