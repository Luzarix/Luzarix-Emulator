// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Both sides of the check's process. The parent starts `<program> gpu-probe <backend> <gpu index>` with the GPU
//! in its environment and a time limit; the child ([`probe_child`]) starts gfxstream once, writing `start` and
//! `ok` to stdout and gfxstream's errors and warnings to stderr.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::host::ChildEnd;

pub const TIMEOUT: Duration = Duration::from_secs(20);
/// The subcommand of the program that runs the child.
pub const SUBCOMMAND: &str = "gpu-probe";
pub const SELECT_GPU: &str = "ANDROID_EMU_VK_SELECT_GPU";
const LOOK_EVERY: Duration = Duration::from_millis(10);

fn drain(pipe: Option<impl Read + Send + 'static>) -> JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            // A read error ends the text where it is.
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

pub(crate) fn run(program: &Path, backend: &Path, gpu_index: u32) -> ChildEnd {
    let mut command = Command::new(program);
    command
        .arg(SUBCOMMAND)
        .arg(backend)
        .arg(gpu_index.to_string())
        .env(SELECT_GPU, gpu_index.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(folder) = backend.parent().filter(|p| !p.as_os_str().is_empty()) {
        command.current_dir(folder);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    wait(command, TIMEOUT)
}

fn wait(mut command: Command, limit: Duration) -> ChildEnd {
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return ChildEnd::NotStarted(error.to_string()),
    };
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(LOOK_EVERY),
            _ => break None,
        }
    };
    let Some(status) = status else {
        // It is ended either way; the readers then see the end of the pipes.
        let _ = child.kill();
        let _ = child.wait();
        return ChildEnd::TimedOut;
    };
    ChildEnd::Ended {
        // Windows exit codes are unsigned; a signal (no code) reads as -1 does.
        code: status.code().map_or(u32::MAX, i32::cast_unsigned),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    }
}

fn to_stderr(line: &str) {
    // Nobody is left to tell when stderr is gone.
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// The child: starts gfxstream of `backend` once; returns the exit code. The caller does nothing else in this
/// process and passes its stdout as `out`.
pub fn probe_child(backend: &Path, out: &mut dyn Write) -> i32 {
    // A closed stdout shows to the parent as a failed check.
    let _ = writeln!(out, "start").and_then(|()| out.flush());
    match luz_platform::gfxstream::start_once(backend, to_stderr) {
        Ok(()) => {
            let _ = writeln!(out, "ok").and_then(|()| out.flush());
            0
        }
        Err(error) => {
            to_stderr(&error);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_is_missing_is_not_started() {
        let end = run(Path::new("no-such-program"), Path::new("x.dll"), 0);
        assert!(matches!(end, ChildEnd::NotStarted(_)));
    }

    #[test]
    fn a_missing_backend_fails_after_the_start() {
        let mut out = Vec::new();
        assert_eq!(probe_child(Path::new("no-such.dll"), &mut out), 1);
        assert_eq!(out, b"start\n");
    }

    #[cfg(windows)]
    #[test]
    fn a_child_is_read_or_killed_at_the_limit() {
        let mut echo = Command::new("cmd");
        echo.args(["/c", "echo start"]).stdout(Stdio::piped());
        let ChildEnd::Ended { code, stdout, .. } = wait(echo, TIMEOUT) else {
            panic!("cmd did not end");
        };
        assert_eq!((code, stdout.trim()), (0, "start"));
        let mut slow = Command::new("ping");
        slow.args(["-n", "30", "127.0.0.1"]).stdout(Stdio::piped());
        assert_eq!(wait(slow, Duration::from_millis(200)), ChildEnd::TimedOut);
    }
}
