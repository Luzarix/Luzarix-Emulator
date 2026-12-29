// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The processes a program started end with it, however it ends.
//!
//! crosvm runs a device in several processes. When the device's runtime was ended or crashed, they stayed: 1.2 GB of
//! memory that belonged to nobody, while the service showed the device as stopped.

use std::io;

/// From now on every process this one starts, and every process those start, ends when this one does: normally, by a
/// crash or by the task manager. Call it before starting any. Windows only; elsewhere nothing happens.
pub fn end_with_this_process() -> io::Result<()> {
    sys::end_with_this_process()
}

/// From now on this process may commit at most `memory` bytes and start no other process, and a crash ends it without a
/// window of Windows: for a process that works on what strangers made. Windows only; elsewhere nothing happens.
pub fn confine_this_process(memory: usize) -> io::Result<()> {
    sys::confine_this_process(memory)
}

#[cfg(windows)]
mod sys {
    use std::io;
    use std::ptr;

    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT,
        JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    pub(super) fn end_with_this_process() -> io::Result<()> {
        limit(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, 0)
    }

    pub(super) fn confine_this_process(memory: usize) -> io::Result<()> {
        let limits = JOB_OBJECT_LIMIT_PROCESS_MEMORY
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        limit(limits, memory)
    }

    /// Puts this process into a job of its own with the limits `flags`.
    fn limit(flags: JOB_OBJECT_LIMIT, memory: usize) -> io::Result<()> {
        // SAFETY: a job without a name that no child inherits; its limits are plain data, zero is "no limit". The
        // handle is closed once on failure and otherwise left to the end of this process: closing it is what ends
        // the job's processes.
        unsafe {
            let job = CreateJobObjectW(ptr::null(), ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = flags;
            limits.BasicLimitInformation.ActiveProcessLimit = 1;
            limits.ProcessMemoryLimit = memory;
            let set = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&limits).cast(),
                size_of_val(&limits) as u32,
            );
            if set == 0 || AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
                let error = io::Error::last_os_error();
                CloseHandle(job);
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod sys {
    pub(super) fn end_with_this_process() -> std::io::Result<()> {
        Ok(())
    }

    pub(super) fn confine_this_process(_: usize) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::io::{BufRead, BufReader, Read};
    use std::process::{Child, ChildStdout, Command, Stdio};

    use super::*;

    const ROLE: &str = "LUZ_TEST_PROCESS_TREE";
    const EXIT_CODE: i32 = 77;

    /// This test program again, running only [`role`], which then plays `role`.
    fn again(role: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["process_tree::tests::role", "--exact", "--nocapture"])
            .env(ROLE, role)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        command
    }

    /// Not a test: what the started copies do. The grandchild keeps the first one's output open while it lives.
    #[test]
    fn role() {
        match std::env::var(ROLE).as_deref() {
            Ok("runtime") => {
                end_with_this_process().unwrap();
                let _child = again("vm").stdout(Stdio::inherit()).spawn().unwrap();
                let mut line = String::new();
                io::stdin().read_line(&mut line).unwrap();
                std::process::exit(EXIT_CODE);
            }
            Ok("confined") => {
                confine_this_process(256 << 20).unwrap();
                assert!(again("vm").spawn().is_err(), "no process of its own");
                let much = Vec::<u8>::new().try_reserve_exact(512 << 20);
                assert!(much.is_err(), "no more memory than it may have");
                std::process::exit(EXIT_CODE);
            }
            Ok("vm") => {
                println!("\nvm runs");
                std::thread::sleep(std::time::Duration::from_secs(120));
            }
            _ => {}
        }
    }

    /// A runtime whose VM runs, and its output.
    fn running() -> (Child, BufReader<ChildStdout>) {
        let mut runtime = again("runtime").spawn().unwrap();
        let mut output = BufReader::new(runtime.stdout.take().unwrap());
        let mut line = String::new();
        while line.trim() != "vm runs" {
            line.clear();
            assert_ne!(output.read_line(&mut line).unwrap(), 0, "the VM started");
        }
        (runtime, output)
    }

    /// The output ends once no process holds it any more, the VM included.
    fn ends_soon(mut output: impl Read) {
        let start = std::time::Instant::now();
        output.read_to_end(&mut Vec::new()).unwrap();
        let took = start.elapsed();
        assert!(took.as_secs() < 60, "the VM went on for {took:?}");
    }

    #[test]
    fn a_killed_runtime_takes_its_vm_along() {
        let (mut runtime, output) = running();
        runtime.kill().unwrap();
        runtime.wait().unwrap();
        ends_soon(output);
    }

    #[test]
    fn a_runtime_that_ends_keeps_its_exit_code() {
        let (mut runtime, output) = running();
        // Closing its input tells it to end.
        drop(runtime.stdin.take());
        assert_eq!(runtime.wait().unwrap().code(), Some(EXIT_CODE));
        ends_soon(output);
    }

    #[test]
    fn a_confined_process_has_its_limits() {
        let mut confined = again("confined").spawn().unwrap();
        assert_eq!(confined.wait().unwrap().code(), Some(EXIT_CODE));
    }
}
