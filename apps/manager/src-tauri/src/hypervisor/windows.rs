// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Running a program of the system folder: elevated through `ShellExecuteExW` with the verb `runas`, or plainly.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{PCWSTR, w};

use super::{Ended, Launch};

/// `System32` as Windows names it, not as an environment variable does: what runs from it is elevated.
pub fn system_folder() -> io::Result<PathBuf> {
    let mut buffer = [0u16; 260];
    // SAFETY: the buffer is writable for its whole length, which the call is told.
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

/// Not elevated, no console window; waits.
pub fn run_plain(launch: &Launch) -> io::Result<Ended> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = Command::new(&launch.program)
        .raw_arg(launch.arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    Ok(Ended::Code(status.code().unwrap_or(1) as u32))
}

/// Windows asks the user for the administrator permission; waits for the program's end.
pub fn run_elevated(launch: &Launch) -> io::Result<Ended> {
    let file: Vec<u16> = launch
        .program
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let arguments: Vec<u16> = launch.arguments.encode_utf16().chain([0]).collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: COM for the shell on this thread, undone below when this call did it.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    // SAFETY: `info` and the strings it points to live until the call returns (`SEE_MASK_NOASYNC`).
    let started = unsafe { ShellExecuteExW(&mut info) };
    if com.is_ok() {
        // SAFETY: balances the successful initialisation above.
        unsafe { CoUninitialize() };
    }
    match started {
        Ok(()) => wait(info.hProcess),
        Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => Ok(Ended::Refused),
        Err(error) => Err(error.into()),
    }
}

/// Waits for the process and closes its handle.
fn wait(process: HANDLE) -> io::Result<Ended> {
    let mut code = 0u32;
    // SAFETY: `process` is the handle `ShellExecuteExW` gave this caller; it is closed once, here.
    let read = unsafe {
        let read = if WaitForSingleObject(process, INFINITE) == WAIT_OBJECT_0 {
            GetExitCodeProcess(process, &mut code).map_err(io::Error::from)
        } else {
            Err(io::Error::last_os_error())
        };
        let _ = CloseHandle(process);
        read
    };
    read.map(|()| Ended::Code(code))
}
