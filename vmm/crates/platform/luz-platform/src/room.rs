// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Room on a volume and what a file really takes of it.

use std::io;
use std::path::Path;

/// Bytes the current user may still write to the volume of `folder`.
pub fn free_bytes(folder: &Path) -> io::Result<u64> {
    sys::free_bytes(folder)
}

/// Bytes `file` takes on its volume: the holes of a sparse file take none.
pub fn taken_bytes(file: &Path) -> io::Result<u64> {
    sys::taken_bytes(file)
}

#[cfg(windows)]
mod sys {
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{GetLastError, NO_ERROR, SetLastError};
    use windows_sys::Win32::Storage::FileSystem::{
        GetCompressedFileSizeW, GetDiskFreeSpaceExW, INVALID_FILE_SIZE,
    };

    fn wide(path: &Path) -> io::Result<Vec<u16>> {
        let path = std::path::absolute(path)?;
        Ok(path.as_os_str().encode_wide().chain([0]).collect())
    }

    pub(super) fn free_bytes(folder: &Path) -> io::Result<u64> {
        let folder = wide(folder)?;
        let mut free = 0u64;
        // SAFETY: `folder` ends with a zero, `free` is writable, the other results are not asked for.
        let done = unsafe {
            GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, ptr::null_mut(), ptr::null_mut())
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(free)
    }

    pub(super) fn taken_bytes(file: &Path) -> io::Result<u64> {
        let file = wide(file)?;
        let mut high = 0u32;
        // SAFETY: `file` ends with a zero and `high` is writable; the last error tells a size of 0xFFFFFFFF from a
        // failure, so it is cleared before.
        let (low, error) = unsafe {
            SetLastError(NO_ERROR);
            let low = GetCompressedFileSizeW(file.as_ptr(), &mut high);
            (low, GetLastError())
        };
        if low == INVALID_FILE_SIZE && error != NO_ERROR {
            return Err(io::Error::from_raw_os_error(error.cast_signed()));
        }
        Ok(u64::from(high) << 32 | u64::from(low))
    }
}

#[cfg(not(windows))]
mod sys {
    use std::io;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    pub(super) fn free_bytes(_folder: &Path) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(super) fn taken_bytes(file: &Path) -> io::Result<u64> {
        Ok(std::fs::metadata(file)?.blocks() * 512)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::fs::File;
    use std::io::{Seek, SeekFrom, Write};

    use super::*;

    #[test]
    fn a_sparse_file_takes_what_was_written_to_it() {
        let path = std::env::temp_dir().join(format!("luz-room-{}", std::process::id()));
        let mut file = File::create(&path).unwrap();
        crate::file::mark_sparse(&file).unwrap();
        file.seek(SeekFrom::Start(64 << 20)).unwrap();
        file.write_all(&[1; 4096]).unwrap();
        file.sync_all().unwrap();
        drop(file);
        let taken = taken_bytes(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!((4096..(1 << 20)).contains(&taken), "{taken}");
        assert!(taken_bytes(&path).is_err(), "no such file");
        assert!(free_bytes(&std::env::temp_dir()).unwrap() > 0);
    }
}
