// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! crosvm's control pipe, through crosvm's own command line: the program that runs the device is the one that knows
//! its messages.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::spec::DeviceSpec;
use crate::vm;

/// Writing the memory of a large device to a slow disk takes this long at most; a crosvm that hangs is not waited for.
const TIMEOUT: Duration = Duration::from_secs(180);
const POLL: Duration = Duration::from_millis(10);

pub(super) struct Control<'a> {
    crosvm: &'a Path,
    pipe: String,
}

impl<'a> Control<'a> {
    /// `None`: this device cannot be saved while it runs.
    pub fn of(spec: &'a DeviceSpec) -> Option<Control<'a>> {
        Some(Control {
            crosvm: &spec.crosvm,
            pipe: spec.control_pipe()?,
        })
    }

    /// Stops the processors and the devices, and the time with them.
    pub fn suspend(&self) -> Result<(), String> {
        self.ask(&["suspend", "--full", &self.pipe])
    }

    /// The suspended machine goes on.
    pub fn resume(&self) -> Result<(), String> {
        self.ask(&["resume", "--full", &self.pipe])
    }

    /// Writes the suspended machine to `folder`, which crosvm makes.
    pub fn save(&self, folder: &Path) -> Result<(), String> {
        let folder = folder.display().to_string();
        self.ask(&["snapshot", "take", "--compress-memory", &folder, &self.pipe])
    }

    fn ask(&self, args: &[&str]) -> Result<(), String> {
        let mut command = Command::new(self.crosvm);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        if let Some(folder) = self.crosvm.parent().filter(|folder| folder.is_dir()) {
            command.current_dir(folder);
        }
        vm::no_window(&mut command);
        let what = args[0];
        let mut child = command.spawn().map_err(|e| format!("crosvm {what}: {e}"))?;
        let done = wait(&mut child).map_err(|e| format!("crosvm {what}: {e}"))?;
        if done {
            return Ok(());
        }
        let mut said = String::new();
        if let Some(mut errors) = child.stderr.take() {
            let _ = errors.read_to_string(&mut said);
        }
        let last = said.lines().rev().find(|line| !line.trim().is_empty());
        Err(format!(
            "crosvm {what} failed: {}",
            last.unwrap_or("it gave no reason").trim()
        ))
    }
}

/// Whether the command succeeded; one that takes too long is ended.
fn wait(child: &mut Child) -> Result<bool, String> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("no answer in {} s", TIMEOUT.as_secs()));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}
