// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The server end of a pipe is the current user's alone (Windows). Another account is played by this
//! process's own token with the user's SID made deny-only: Windows then checks access as for a stranger who
//! is still in the groups a stranger would be in (Everyone, Users, Authenticated Users). The default access
//! list of a named pipe lets Everyone read; ours must refuse even that.
#![cfg(windows)]

use std::ffi::c_void;
use std::ptr;
use std::thread;
use std::time::Duration;

use luz_platform::pipe::{PipeListener, PipeStream};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, GENERIC_READ, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::{
    CreateRestrictedToken, GetTokenInformation, ImpersonateLoggedOnUser, RevertToSelf,
    SID_AND_ATTRIBUTES, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_IMPERSONATE, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, OPEN_EXISTING};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// This process's token with the user's SID deny-only.
fn stranger_token() -> HANDLE {
    let mut token: HANDLE = ptr::null_mut();
    let access = TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_IMPERSONATE | TOKEN_ASSIGN_PRIMARY;
    // SAFETY: the pseudo handle of this process; `token` receives a handle owned by the caller.
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut token) };
    assert_ne!(opened, 0, "process token");
    let mut buffer = vec![0u64; 64];
    let mut needed = 0u32;
    // SAFETY: `buffer` holds 512 bytes, enough for a TOKEN_USER with its SID.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast::<c_void>(),
            512,
            &mut needed,
        )
    };
    assert_ne!(read, 0, "token user");
    // SAFETY: GetTokenInformation(TokenUser) wrote a TOKEN_USER at the start of `buffer`.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let disable = [SID_AND_ATTRIBUTES {
        Sid: user.User.Sid,
        Attributes: 0,
    }];
    let mut stranger: HANDLE = ptr::null_mut();
    // SAFETY: `token` is valid; `disable` points at a SID inside `buffer`, alive for the call.
    let made = unsafe {
        CreateRestrictedToken(
            token,
            0,
            1,
            disable.as_ptr(),
            0,
            ptr::null(),
            0,
            ptr::null(),
            &mut stranger,
        )
    };
    assert_ne!(made, 0, "restricted token");
    // SAFETY: closes the process token opened above, once.
    unsafe { CloseHandle(token) };
    stranger
}

/// Opens `name` for reading as the stranger; returns the Windows error, or 0 when it opened.
fn open_as_stranger(name: &str) -> u32 {
    let stranger = stranger_token();
    let name = wide(name);
    // SAFETY: `stranger` is a valid token for this thread to impersonate until RevertToSelf below.
    assert_ne!(unsafe { ImpersonateLoggedOnUser(stranger) }, 0);
    // SAFETY: `name` is NUL-terminated UTF-16; read access only, no template.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_READ,
            0,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        )
    };
    // SAFETY: reads this thread's last error, set by CreateFileW above.
    let last = unsafe { GetLastError() };
    let error = if handle == INVALID_HANDLE_VALUE {
        last
    } else {
        0
    };
    // SAFETY: ends the impersonation started above; then closes what was opened.
    unsafe {
        RevertToSelf();
        if handle != INVALID_HANDLE_VALUE {
            CloseHandle(handle);
        }
        CloseHandle(stranger);
    }
    error
}

#[test]
fn another_account_cannot_even_read() {
    let name = format!(r"\\.\pipe\luz-platform-test-access-{}", std::process::id());
    let mut listener = PipeListener::bind(&name).expect("server");
    let accepting = thread::spawn(move || listener.accept().map(|_| ()));
    assert_eq!(open_as_stranger(&name), ERROR_ACCESS_DENIED);
    // The user itself still connects.
    let _client = PipeStream::connect(&name, Duration::from_secs(5)).expect("the user connects");
    accepting.join().expect("accept thread").expect("accepted");
}
