// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Windows: other processes of the host, held open, and the tree of those a process started.

use std::collections::HashMap;
use std::io;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, GetProcessTimes, OpenProcess};

/// `GetExitCodeProcess` of a process that runs.
const STILL_ACTIVE: u32 = 259;

pub fn checked(done: i32) -> io::Result<()> {
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A process held open, so its id is not given to another one.
pub struct Process(HANDLE);

// SAFETY: a process handle may be used from any thread; `Process` is its only owner.
unsafe impl Send for Process {}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `Process::open` and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// In units of 100 ns.
pub struct Times {
    pub created: u64,
    /// Processor time of all its threads.
    pub busy: u64,
}

impl Process {
    /// With `access`, which has to allow queries; `None` for a process that ended.
    pub fn open(pid: u32, access: u32) -> io::Result<Option<Process>> {
        // SAFETY: no pointers; the handle is owned by `Process`.
        let handle = unsafe { OpenProcess(access, 0, pid) };
        if handle.is_null() {
            let error = io::Error::last_os_error();
            let gone = error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32);
            return if gone { Ok(None) } else { Err(error) };
        }
        let process = Process(handle);
        Ok((!process.ended()).then_some(process))
    }

    /// Valid as long as this process is held.
    pub fn handle(&self) -> HANDLE {
        self.0
    }

    pub fn ended(&self) -> bool {
        let mut code = 0;
        // SAFETY: the handle is open with query access; `code` is writable.
        let known = unsafe { GetExitCodeProcess(self.0, &mut code) } != 0;
        known && code != STILL_ACTIVE
    }

    pub fn times(&self) -> io::Result<Times> {
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        // SAFETY: the handle is open with query access; the four times are writable.
        checked(unsafe { GetProcessTimes(self.0, created, exited, kernel, user) })?;
        let [created, _, kernel, user] =
            times.map(|time| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime));
        Ok(Times {
            created,
            busy: kernel + user,
        })
    }
}

/// Visits `roots` and everything they started. `visit` gets an id and the creation time of the process that started it
/// (0 for a root), and answers the creation time of this one, or `None` when it ended or is older than its supposed
/// parent: the parent's id belonged to another process before. Goes on after an error and reports the first.
pub fn visit_tree(
    roots: &[u32],
    mut visit: impl FnMut(u32, u64) -> io::Result<Option<u64>>,
) -> io::Result<()> {
    let children = children_by_parent()?;
    let mut refusal = None;
    let mut left: Vec<(u32, u64)> = roots.iter().map(|root| (*root, 0)).collect();
    while let Some((pid, born_after)) = left.pop() {
        match visit(pid, born_after) {
            Ok(Some(created)) => {
                let started = children.get(&pid).into_iter().flatten();
                left.extend(started.map(|child| (*child, created)));
            }
            Ok(None) => {}
            Err(error) => {
                refusal.get_or_insert(error);
            }
        }
    }
    refusal.map_or(Ok(()), Err)
}

/// The processes of the host by the id of the one that started them.
pub fn children_by_parent() -> io::Result<HashMap<u32, Vec<u32>>> {
    // SAFETY: no pointers; the snapshot is closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    // SAFETY: a valid snapshot and a writable entry with its size set.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while more {
        let parent = children.entry(entry.th32ParentProcessID).or_default();
        parent.push(entry.th32ProcessID);
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    // SAFETY: the snapshot was made above and is closed once.
    unsafe { CloseHandle(snapshot) };
    Ok(children)
}
