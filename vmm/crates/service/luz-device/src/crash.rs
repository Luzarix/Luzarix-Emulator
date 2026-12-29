// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What crosvm leaves behind when one of its processes crashes (crosvm patch 0018): a line in `crosvm-crash.log` with
//! the place of the crash, and a minidump next to it. Older packs write neither.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The variable that names the folder for both.
pub const VARIABLE: &str = "LUZ_CRASH_DIR";
const LOG: &str = "crosvm-crash.log";
/// Minidumps of earlier runs that stay when a device starts again.
const KEPT_DUMPS: usize = 4;

/// The records of one run: what the log held before it is not looked at.
#[derive(Debug)]
pub struct CrashRecords {
    log: PathBuf,
    seen: u64,
}

impl CrashRecords {
    /// To be called before crosvm starts; removes all but the latest dumps of earlier runs.
    pub fn begin(folder: &Path) -> CrashRecords {
        remove_old_dumps(folder);
        let log = folder.join(LOG);
        let seen = fs::metadata(&log).map_or(0, |file| file.len());
        CrashRecords { log, seen }
    }

    /// The first crash of this run: a process that ends takes others with it, which may crash in turn.
    pub fn first(&self) -> Option<String> {
        let mut file = fs::File::open(&self.log).ok()?;
        file.seek(SeekFrom::Start(self.seen)).ok()?;
        let mut added = Vec::new();
        file.read_to_end(&mut added).ok()?;
        let added = String::from_utf8_lossy(&added);
        let line = added.lines().map(str::trim).find(|line| !line.is_empty())?;
        Some(line.to_string())
    }
}

fn remove_old_dumps(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let is_dump = |name: &str| name.starts_with("crosvm-crash-") && name.ends_with(".dmp");
    let mut dumps: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(is_dump))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    dumps.sort();
    let old = dumps.len().saturating_sub(KEPT_DUMPS);
    for (_, dump) in dumps.drain(..old) {
        let _ = fs::remove_file(dump);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_crashes_of_this_run_count() {
        let folder = std::env::temp_dir().join(format!("luz-crash-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(CrashRecords::begin(&folder).first(), None);
        let earlier = "crosvm run-main (pid 1) crashed: 0xc0000005 at a.dll+0x1\n";
        fs::write(folder.join(LOG), earlier).unwrap();
        for dump in 0..6 {
            fs::write(folder.join(format!("crosvm-crash-{dump}.dmp")), b"MDMP").unwrap();
        }
        let records = CrashRecords::begin(&folder);
        assert_eq!(records.first(), None);
        let both = format!("{earlier}crosvm device (pid 2) crashed: 0x2\ncrosvm (pid 3) crashed\n");
        fs::write(folder.join(LOG), both).unwrap();
        assert_eq!(
            records.first().as_deref(),
            Some("crosvm device (pid 2) crashed: 0x2")
        );
        // The dumps that stay and the log.
        assert_eq!(fs::read_dir(&folder).unwrap().count(), KEPT_DUMPS + 1);
        fs::remove_dir_all(&folder).unwrap();
    }
}
