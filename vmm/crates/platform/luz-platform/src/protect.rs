// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Small secrets in files, sealed for the current user of this computer: the system's own data protection (DPAPI) on
//! Windows. The Keychain comes with the macOS port; until then sealing is `Unsupported` there.

use std::io;

/// Seals `secret` for the current user. `purpose` has to be the same again to open it: what one part of the program
/// sealed is no other part's.
pub fn seal(secret: &[u8], purpose: &str) -> io::Result<Vec<u8>> {
    sys::seal(secret, purpose)
}

/// Opens what [`seal`] made; fails for another user, on another computer, for another purpose and for changed bytes.
pub fn unseal(sealed: &[u8], purpose: &str) -> io::Result<Vec<u8>> {
    sys::unseal(sealed, purpose)
}

#[cfg(windows)]
mod sys {
    use std::io;
    use std::ptr;
    use std::slice;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    fn borrowed(bytes: &[u8]) -> io::Result<CRYPT_INTEGER_BLOB> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(bytes.len()).map_err(io::Error::other)?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }

    const NOTHING: CRYPT_INTEGER_BLOB = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    /// The bytes of a call that reported `done`.
    fn taken(done: i32, output: CRYPT_INTEGER_BLOB) -> io::Result<Vec<u8>> {
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        if output.pbData.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: a call that succeeded gives `cbData` bytes at `pbData`.
        let bytes = unsafe { slice::from_raw_parts(output.pbData, output.cbData as usize) };
        let bytes = bytes.to_vec();
        // SAFETY: the call allocated the buffer with LocalAlloc; it is freed once and not used after.
        unsafe { LocalFree(output.pbData.cast()) };
        Ok(bytes)
    }

    pub(super) fn seal(secret: &[u8], purpose: &str) -> io::Result<Vec<u8>> {
        let (input, purpose) = (borrowed(secret)?, borrowed(purpose.as_bytes())?);
        let mut output = NOTHING;
        // SAFETY: both blobs point to bytes that live through the call, which only reads them; the other pointers may
        // be null; `output` is writable.
        let done = unsafe {
            CryptProtectData(
                &input,
                ptr::null(),
                &purpose,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        taken(done, output)
    }

    pub(super) fn unseal(sealed: &[u8], purpose: &str) -> io::Result<Vec<u8>> {
        let (input, purpose) = (borrowed(sealed)?, borrowed(purpose.as_bytes())?);
        let mut output = NOTHING;
        // SAFETY: as in `seal`.
        let done = unsafe {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                &purpose,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        taken(done, output)
    }
}

#[cfg(not(windows))]
mod sys {
    use std::io;

    fn unsupported() -> io::Error {
        let message = "passwords cannot be sealed on this system yet";
        io::Error::new(io::ErrorKind::Unsupported, message)
    }

    pub(super) fn seal(_: &[u8], _: &str) -> io::Result<Vec<u8>> {
        Err(unsupported())
    }

    pub(super) fn unseal(_: &[u8], _: &str) -> io::Result<Vec<u8>> {
        Err(unsupported())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_secret_opens_for_its_purpose_alone() {
        let sealed = seal(b"hunter2", "a").unwrap();
        assert!(!sealed.windows(7).any(|part| part == b"hunter2"));
        assert_eq!(unseal(&sealed, "a").unwrap(), b"hunter2");
        assert!(unseal(&sealed, "b").is_err());
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(unseal(&changed, "a").is_err());
        assert!(unseal(&sealed[..sealed.len() / 2], "a").is_err());
        assert!(unseal(b"", "a").is_err());
        assert_eq!(unseal(&seal(b"", "a").unwrap(), "a").unwrap(), b"");
    }
}
