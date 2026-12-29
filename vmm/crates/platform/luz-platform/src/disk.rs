// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a disk has left and how fast it takes data (`host.check` `limits`, ADR 0046).

use std::io;
use std::path::Path;
use std::time::Duration;

/// Bytes the current user may still write to the volume of `folder`.
pub fn free_bytes(folder: &Path) -> io::Result<u64> {
    sys::free_bytes(folder)
}

/// Bytes per second the disk of `folder` takes: writes up to `limit` bytes past the system's cache, for at most `time`.
/// The file is deleted however the measurement ends, also when the process dies.
pub fn write_speed(folder: &Path, limit: u64, time: Duration) -> io::Result<u64> {
    sys::write_speed(folder, limit, time)
}

#[cfg(windows)]
mod sys {
    use std::fs::OpenOptions;
    use std::io::{self, Write};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;
    use std::ptr;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_NO_BUFFERING, FILE_FLAG_WRITE_THROUGH,
        GetDiskFreeSpaceExW,
    };

    /// Unbuffered writes need a buffer and a length of whole sectors.
    const SECTOR: usize = 4096;
    const CHUNK: usize = 1 << 20;

    pub(super) fn free_bytes(folder: &Path) -> io::Result<u64> {
        let path = std::path::absolute(folder)?;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0u64;
        // SAFETY: `name` ends with a zero and lives through the call, `free` is writable; the other results are
        // not asked for.
        let done = unsafe {
            GetDiskFreeSpaceExW(name.as_ptr(), &mut free, ptr::null_mut(), ptr::null_mut())
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(free)
    }

    pub(super) fn write_speed(folder: &Path, limit: u64, time: Duration) -> io::Result<u64> {
        let path = folder.join(format!("disk-speed-{}.tmp", std::process::id()));
        let flags = FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH | FILE_FLAG_DELETE_ON_CLOSE;
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .custom_flags(flags)
            .open(path)?;
        // Not zeroes: a disk may store those without writing them.
        let buffer: Vec<u8> = (0..CHUNK + SECTOR).map(|i| (i % 251) as u8).collect();
        let start = buffer.as_ptr().align_offset(SECTOR);
        let chunk = buffer
            .get(start..start + CHUNK)
            .ok_or_else(|| io::Error::other("no aligned buffer"))?;
        let (began, mut written) = (Instant::now(), 0u64);
        while written < limit && began.elapsed() < time {
            file.write_all(chunk)?;
            written += CHUNK as u64;
        }
        let micros = began.elapsed().as_micros().max(1);
        Ok(u64::try_from(u128::from(written) * 1_000_000 / micros).unwrap_or(u64::MAX))
    }
}

#[cfg(not(windows))]
mod sys {
    use std::io;
    use std::path::Path;
    use std::time::Duration;

    fn unsupported() -> io::Error {
        let message = "the disk is not measured on this system";
        io::Error::new(io::ErrorKind::Unsupported, message)
    }

    pub(super) fn free_bytes(_folder: &Path) -> io::Result<u64> {
        Err(unsupported())
    }

    pub(super) fn write_speed(_folder: &Path, _limit: u64, _time: Duration) -> io::Result<u64> {
        Err(unsupported())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_folder_has_space_and_a_speed_and_keeps_no_file() {
        let folder = std::env::temp_dir().join(format!("luz-disk-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(free_bytes(&folder).unwrap() > 0);
        let speed = write_speed(&folder, 4 << 20, Duration::from_secs(2)).unwrap();
        assert!(speed > 0);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
