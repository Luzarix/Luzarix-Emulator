// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the standard library cannot ask of a file.

use std::fs::File;
use std::io::{self, Write};
use std::ops::Range;
use std::path::Path;

/// Makes `file` sparse: ranges that were never written take no disk space. Windows needs the mark before the
/// file grows, else NTFS allocates and zeroes everything up to its end; elsewhere files are sparse by themselves.
/// A volume without sparse files (FAT32, exFAT) returns an error.
pub fn mark_sparse(file: &File) -> io::Result<()> {
    sys::mark_sparse(file)
}

/// The parts of `file` that take room on the disk, in order; everything between them reads as zeros. Where the system does
/// not tell, the whole file is one part.
pub fn stored_ranges(file: &File) -> io::Result<Vec<Range<u64>>> {
    let bytes = file.metadata()?.len();
    if bytes == 0 {
        return Ok(Vec::new());
    }
    let whole = |_| std::iter::once(0..bytes).collect();
    Ok(sys::stored_ranges(file, bytes).unwrap_or_else(whole))
}

/// Creates `path` for writing, readable and writable for the current user alone, whatever the folder allows. Fails when
/// it exists: an existing file would keep its own access list. A volume without access lists (FAT32, exFAT) cannot
/// protect it.
pub fn create_private(path: &Path) -> io::Result<File> {
    sys::create_private(path)
}

/// Writes `folder/name` whole or not at all, for the current user alone: the folder may lie on a drive whose folders
/// everybody on this computer reads.
pub fn write_private(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let part = folder.join(format!("{name}.part"));
    let _ = std::fs::remove_file(&part);
    let mut file = create_private(&part)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(part, folder.join(name))
}

#[cfg(windows)]
mod sys {
    use std::fs::File;
    use std::io;
    use std::ops::Range;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::System::IO::DeviceIoControl;

    use crate::pipe::UserOnly;

    pub(super) fn create_private(path: &Path) -> io::Result<File> {
        let security = UserOnly::new()?;
        let attributes = security.attributes();
        let path = std::path::absolute(path)?;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `name` ends with a zero, `attributes` and the descriptor behind it live through the call.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_WRITE,
                0,
                &attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a valid handle that nobody else owns.
        Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
    const FSCTL_QUERY_ALLOCATED_RANGES: u32 = 0x0009_40CF;
    /// Ranges asked for at once.
    const ASKED: usize = 1024;

    /// `FILE_ALLOCATED_RANGE_BUFFER`.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Stored {
        offset: i64,
        length: i64,
    }

    pub(super) fn stored_ranges(file: &File, bytes: u64) -> io::Result<Vec<Range<u64>>> {
        let mut found = Vec::new();
        let mut from = 0;
        while from < bytes {
            let (part, more) = stored_after(file, from, bytes)?;
            found.extend(part);
            match found.last() {
                Some(last) if more => from = last.end,
                _ => break,
            }
        }
        Ok(found)
    }

    /// The first ranges of `from..to`, and whether there are more after them.
    fn stored_after(file: &File, from: u64, to: u64) -> io::Result<(Vec<Range<u64>>, bool)> {
        let asked = Stored {
            offset: from.cast_signed(),
            length: (to - from).cast_signed(),
        };
        let mut found = vec![Stored::default(); ASKED];
        let mut returned = 0u32;
        // SAFETY: the handle is open for the whole call; input and output point to values of the request's own layout with
        // their sizes in bytes; `returned` is writable and the call is synchronous (no OVERLAPPED).
        let done = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_QUERY_ALLOCATED_RANGES,
                ptr::from_ref(&asked).cast(),
                size_of::<Stored>() as u32,
                found.as_mut_ptr().cast(),
                (ASKED * size_of::<Stored>()) as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        let error = io::Error::last_os_error();
        let more = done == 0 && error.raw_os_error() == Some(ERROR_MORE_DATA.cast_signed());
        if done == 0 && !more {
            return Err(error);
        }
        found.truncate(returned as usize / size_of::<Stored>());
        let ranges = found.iter().map(|part| {
            let start = part.offset.cast_unsigned();
            start..(start + part.length.cast_unsigned()).min(to)
        });
        Ok((ranges.collect(), more))
    }

    pub(super) fn mark_sparse(file: &File) -> io::Result<()> {
        let mut returned = 0u32;
        // SAFETY: the handle is open for the whole call; the request takes no input and gives no output, so both
        // buffers are null with length 0; `returned` is writable and the call is synchronous (no OVERLAPPED).
        let done = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_SPARSE,
                ptr::null(),
                0,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod sys {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::ops::Range;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::Path;

    pub(super) fn create_private(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }

    pub(super) fn mark_sparse(_file: &File) -> io::Result<()> {
        Ok(())
    }

    pub(super) fn stored_ranges(_file: &File, _bytes: u64) -> io::Result<Vec<Range<u64>>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::io::{Seek, SeekFrom};
    use std::os::windows::fs::MetadataExt;

    use super::*;

    const FILE_ATTRIBUTE_SPARSE_FILE: u32 = 0x200;

    #[test]
    fn a_private_file_is_for_the_current_user_alone() {
        let folder = std::env::temp_dir().join(format!("luz private-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (part, path) = (folder.join("key.part"), folder.join("key"));
        let mut file = create_private(&part).unwrap();
        file.write_all(b"secret").unwrap();
        drop(file);
        assert!(create_private(&part).is_err(), "never an existing file");
        // Moving it within the volume keeps the access list.
        std::fs::rename(&part, &path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"secret");
        let listed = std::process::Command::new("icacls").arg(&path).output();
        let listed = String::from_utf8_lossy(&listed.unwrap().stdout).into_owned();
        std::fs::remove_dir_all(&folder).unwrap();
        // One entry, with full access and not inherited ("(I)").
        assert_eq!(listed.matches("(F)").count(), 1, "{listed}");
        assert_eq!(listed.matches(":(").count(), 1, "{listed}");
        assert!(!listed.contains("(I)"), "{listed}");
    }

    #[test]
    fn what_a_sparse_file_stores_is_found_and_the_rest_is_not() {
        let path = std::env::temp_dir().join(format!("luz-stored-{}", std::process::id()));
        let mut file = File::create(&path).unwrap();
        assert!(stored_ranges(&file).unwrap().is_empty(), "an empty file");
        mark_sparse(&file).unwrap();
        // More parts than one question answers.
        let (parts, step) = (1500u64, 256u64 << 10);
        for part in 0..parts {
            file.seek(SeekFrom::Start(part * step)).unwrap();
            file.write_all(&[7; 100]).unwrap();
        }
        file.set_len(parts * step + 5).unwrap();
        drop(file);
        let file = File::open(&path).unwrap();
        let ranges = stored_ranges(&file).unwrap();
        drop(file);
        std::fs::remove_file(&path).unwrap();
        assert!((0..parts).all(|part| ranges.iter().any(|range| range.contains(&(part * step)))));
        assert!(ranges.is_sorted_by(|a, b| a.end <= b.start), "in order");
        let stored: u64 = ranges.iter().map(|range| range.end - range.start).sum();
        assert!(stored <= parts * (64 << 10), "{stored}");
    }

    #[test]
    fn a_marked_file_is_sparse_and_reads_back() {
        let path = std::env::temp_dir().join(format!("luz-sparse-{}", std::process::id()));
        let mut file = File::create(&path).unwrap();
        mark_sparse(&file).unwrap();
        file.seek(SeekFrom::Start(64 << 20)).unwrap();
        file.write_all(b"end").unwrap();
        drop(file);
        let attributes = std::fs::metadata(&path).unwrap().file_attributes();
        let data = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_ne!(attributes & FILE_ATTRIBUTE_SPARSE_FILE, 0);
        assert_eq!(data.len(), (64 << 20) + 3);
        assert!(data.ends_with(b"\0end"));
    }
}
