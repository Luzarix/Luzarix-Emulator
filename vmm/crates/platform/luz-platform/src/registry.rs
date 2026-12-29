// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Windows only: read-only reads of the registry, always in its 64-bit view: single values of `HKEY_LOCAL_MACHINE` and
//! the names a key holds. The host check reads what the system itself records (for example the installed Visual C++
//! runtime); nothing here writes or creates a key.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::ptr;

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_WOW64_64KEY,
    RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegCloseKey, RegEnumValueW,
    RegGetValueW, RegOpenKeyExW,
};

/// The longest name of a value, in UTF-16 units, with its NUL.
const LONGEST_NAME: usize = 16_384;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    LocalMachine,
    CurrentUser,
}

/// An open key; closed when dropped.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key was opened by `value_names` and is closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(Some(0)).collect()
}

/// `Ok(true)`: the value was read; `Ok(false)`: the key or the value does not exist; anything else is an error.
fn outcome(status: WIN32_ERROR) -> io::Result<bool> {
    match status {
        ERROR_SUCCESS => Ok(true),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(false),
        other => Err(io::Error::from_raw_os_error(other as i32)),
    }
}

/// The `REG_DWORD` value `name` of `HKEY_LOCAL_MACHINE\<subkey>`; `None` when the key or the value is missing.
pub fn local_machine_dword(subkey: &str, name: &str) -> io::Result<Option<u32>> {
    let (subkey, name) = (wide(subkey), wide(name));
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: both names are NUL-terminated UTF-16; `data` is a writable u32 and `size` holds its size in bytes;
    // the type pointer may be null; the call only reads the registry.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD | RRF_SUBKEY_WOW6464KEY,
            ptr::null_mut(),
            (&raw mut data).cast(),
            &mut size,
        )
    };
    Ok(outcome(status)?.then_some(data))
}

/// The `REG_SZ` value `name` of `HKEY_LOCAL_MACHINE\<subkey>`; `None` when the key or the value is missing.
pub fn local_machine_string(subkey: &str, name: &str) -> io::Result<Option<String>> {
    let (subkey, name) = (wide(subkey), wide(name));
    let flags = RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY;
    let mut size = 0u32;
    // SAFETY: both names are NUL-terminated UTF-16; a null data pointer asks only for the size in bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            name.as_ptr(),
            flags,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut size,
        )
    };
    if !outcome(status)? {
        return Ok(None);
    }
    // Room for the NUL terminator, and for a value that grew between the two calls.
    let mut buffer = vec![0u16; size as usize / 2 + 2];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: as above; `buffer` is writable for `bytes` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            name.as_ptr(),
            flags,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if !outcome(status)? {
        return Ok(None);
    }
    // `bytes` counts the NUL terminator.
    let units = (bytes as usize / 2).min(buffer.len());
    let text = &buffer[..units];
    let end = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    Ok(Some(String::from_utf16_lossy(&text[..end])))
}

/// The names of the values of `subkey`; none when the key is missing.
pub fn value_names(hive: Hive, subkey: &str) -> io::Result<Vec<String>> {
    let root = match hive {
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        Hive::CurrentUser => HKEY_CURRENT_USER,
    };
    let subkey = wide(subkey);
    let mut key: HKEY = ptr::null_mut();
    let access = KEY_QUERY_VALUE | KEY_WOW64_64KEY;
    // SAFETY: the name is NUL-terminated UTF-16 and `key` is writable.
    let status = unsafe { RegOpenKeyExW(root, subkey.as_ptr(), 0, access, &mut key) };
    if !outcome(status)? {
        return Ok(Vec::new());
    }
    let key = Key(key);
    let mut buffer = vec![0u16; LONGEST_NAME];
    let mut names = Vec::new();
    loop {
        let mut units = buffer.len() as u32;
        // SAFETY: an open key; `buffer` is writable for `units` units; type and data are not asked for.
        let status = unsafe {
            RegEnumValueW(
                key.0,
                names.len() as u32,
                buffer.as_mut_ptr(),
                &mut units,
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if status == ERROR_NO_MORE_ITEMS || !outcome(status)? {
            return Ok(names);
        }
        // Without the NUL terminator.
        names.push(String::from_utf16_lossy(&buffer[..units as usize]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

    #[test]
    fn reads_a_dword_the_system_always_has() {
        let major = local_machine_dword(CURRENT_VERSION, "CurrentMajorVersionNumber").unwrap();
        assert!(major.is_some_and(|major| major >= 10));
    }

    #[test]
    fn reads_a_string_the_system_always_has() {
        let name = local_machine_string(CURRENT_VERSION, "ProductName").unwrap();
        assert!(name.is_some_and(|name| name.contains("Windows")));
    }

    #[test]
    fn lists_the_values_of_a_key() {
        let names = value_names(Hive::LocalMachine, CURRENT_VERSION).unwrap();
        assert!(names.iter().any(|name| name == "ProductName"), "{names:?}");
        for hive in [Hive::LocalMachine, Hive::CurrentUser] {
            let missing = value_names(hive, r"SOFTWARE\Luzarix\NoSuchKey").unwrap();
            assert!(missing.is_empty());
        }
    }

    #[test]
    fn a_missing_value_or_key_is_none() {
        assert_eq!(
            local_machine_dword(CURRENT_VERSION, "NoSuchValue").unwrap(),
            None
        );
        assert_eq!(
            local_machine_string(r"SOFTWARE\Luzarix\NoSuchKey", "Name").unwrap(),
            None
        );
    }

    #[test]
    fn a_value_of_another_type_is_an_error() {
        assert!(local_machine_string(CURRENT_VERSION, "CurrentMajorVersionNumber").is_err());
    }
}
