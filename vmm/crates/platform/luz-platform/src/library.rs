// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A DLL loaded at run time and its exports. A loaded library stays loaded for the life of the process.

use std::ffi::CStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
    LoadLibraryExW,
};

/// The address of an export: a function pointer whose signature the caller knows.
pub(crate) type Export = unsafe extern "system" fn() -> isize;

pub(crate) struct Library(HMODULE);

impl Library {
    /// A system DLL, by name.
    pub(crate) fn system(name: &str) -> io::Result<Library> {
        Library::load(Path::new(name), LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)
    }

    /// The DLL at `path` (absolute); the libraries it needs are looked for next to it first.
    pub(crate) fn at(path: &Path) -> io::Result<Library> {
        let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;
        Library::load(&std::path::absolute(path)?, flags)
    }

    fn load(path: &Path, flags: u32) -> io::Result<Library> {
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `name` is NUL-terminated UTF-16; the file handle argument must be null.
        let module = unsafe { LoadLibraryExW(name.as_ptr(), ptr::null_mut(), flags) };
        if module.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Library(module))
    }

    pub(crate) fn export(&self, name: &CStr) -> io::Result<Export> {
        // SAFETY: the module stays loaded and `name` is NUL-terminated.
        let address = unsafe { GetProcAddress(self.0, name.as_ptr().cast()) };
        address.ok_or_else(io::Error::last_os_error)
    }
}
