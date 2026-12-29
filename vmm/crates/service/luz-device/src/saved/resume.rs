// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A start that goes on from the state the device was suspended with. Whatever speaks against the state is found
//! before crosvm starts where possible, and the start is then an ordinary boot. A state is used once: the disk moves on
//! with Android.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use luz_control::protocol::types::vm::VmRestored;
use luz_snapshot::{MACHINE, SERVICES, Saved};

use super::machine::machine;
use crate::boot::Progress;
use crate::console::{BOOT_MARK, Console};
use crate::crosvm_log;
use crate::log::Log;
use crate::spec::DeviceSpec;
use crate::vm::{CROSVM_LOG, VmProcess};

/// What the guest's shell answers once Android runs again; the command does not contain it.
const ANSWER: &[u8] = b"luzarix-went-on-42";
const QUESTION: &str = "echo luzarix-went-on-$((40+2))";
const ASK_EVERY: Duration = Duration::from_secs(1);
/// A state that is given up is lost, so a large device on a slow disk and a busy computer gets its time; one that
/// cannot be loaded ends crosvm long before.
const ANSWER_WITHIN: Duration = Duration::from_secs(120);

/// Whether this start finds a state to go on from.
pub fn waits(spec: &DeviceSpec) -> bool {
    !spec.cold && luz_snapshot::suspended(&spec.device_dir).is_some()
}

/// The state this start found, and why it is not used.
#[derive(Default)]
pub(crate) struct Resume {
    saved: Option<Saved>,
    refused: Option<String>,
}

impl Resume {
    /// Takes the state of a suspended device. The services find what they kept through `resume_from`; with a state
    /// refused after that they only go on with an earlier key.
    pub fn find(spec: &mut DeviceSpec) -> Resume {
        let earlier = luz_snapshot::take_refusal(&spec.device_dir);
        let found = luz_snapshot::take_suspended(&spec.device_dir);
        let resume = match found {
            // Asked for a boot: no reason to give.
            Some(_) if spec.cold => Resume::default(),
            None => Resume {
                saved: None,
                refused: earlier,
            },
            Some(Err(error)) => Resume::refuse(error.to_string()),
            Some(Ok(_)) if !spec.saves_memory() => Resume::refuse(format!(
                "a running Android is loaded only with a runtime pack that can, and in the graphics mode \
                 `guest-cpu`; now it is `{}`",
                spec.graphics.name()
            )),
            Some(Ok(saved)) => Resume {
                saved: Some(saved),
                refused: None,
            },
        };
        match &resume.saved {
            Some(saved) => spec.resume_from = Some(saved.folder.join(SERVICES)),
            None => drop(luz_snapshot::resuming_done(&spec.device_dir)),
        }
        resume
    }

    fn refuse(why: String) -> Resume {
        Resume {
            saved: None,
            refused: Some(why),
        }
    }

    /// crosvm's `arguments` with the state to load, when the machine is still the one it was saved on.
    pub fn with_state(&mut self, spec: &DeviceSpec, arguments: &[OsString]) -> Vec<OsString> {
        let mut all = arguments.to_vec();
        let Some(folder) = self.checked(spec, arguments) else {
            return all;
        };
        // The last argument is the kernel.
        let at = all.len().saturating_sub(1);
        all.splice(at..at, ["--restore".into(), folder.into_os_string()]);
        all
    }

    fn checked(&mut self, spec: &DeviceSpec, arguments: &[OsString]) -> Option<PathBuf> {
        let saved = self.saved.take()?;
        let same = saved.manifest.memory.as_ref().map(|memory| {
            let now = machine(spec, arguments).map_err(|error| error.to_string())?;
            let same = memory.machine.same_as(&now);
            same.map_err(|error| error.to_string())
        });
        match same {
            Some(Ok(())) => {
                let folder = saved.folder.join(MACHINE);
                self.saved = Some(saved);
                return Some(folder);
            }
            Some(Err(why)) => self.refused = Some(why),
            None => self.refused = Some("the state has no memory in it".into()),
        }
        drop(luz_snapshot::resuming_done(&spec.device_dir));
        None
    }

    /// What the console shows once Android runs.
    pub fn mark(&self) -> &'static [u8] {
        if self.saved.is_some() {
            ANSWER
        } else {
            BOOT_MARK
        }
    }

    /// Waits until a loaded Android answers. An error ends the run: the state is gone, `saved::load_failed` tells the
    /// program to boot instead.
    /// `None`: an ordinary start.
    pub fn settle(
        self,
        spec: &DeviceSpec,
        process: &VmProcess,
        console: &Console,
        started: Instant,
    ) -> Result<Option<VmRestored>, String> {
        if self.saved.is_none() {
            return Ok(self.refused.map(|why| VmRestored {
                resumed: false,
                refused: Some(why),
                ready_ms: None,
            }));
        }
        if let Err(why) = answered(spec, process, console) {
            process.stop();
            drop(luz_snapshot::resuming_failed(&spec.device_dir, &why));
            return Err(format!("the saved state could not be loaded: {why}"));
        }
        drop(luz_snapshot::resuming_done(&spec.device_dir));
        let ready = started.elapsed().as_millis();
        Ok(Some(VmRestored {
            resumed: true,
            refused: None,
            ready_ms: Some(u64::try_from(ready).unwrap_or(u64::MAX)),
        }))
    }
}

/// A resumed Android has nothing to boot; a state that was not used is told in the log.
pub(crate) fn note(log: &Log, progress: &Progress, restored: Option<&VmRestored>) {
    match restored {
        Some(state) if state.resumed => progress.skip(),
        Some(state) => log.warn(&format!(
            "the saved state was not used, Android boots: {}",
            state.refused.as_deref().unwrap_or_default()
        )),
        None => {}
    }
}

fn answered(spec: &DeviceSpec, process: &VmProcess, console: &Console) -> Result<(), String> {
    let deadline = Instant::now() + ANSWER_WITHIN;
    while Instant::now() < deadline {
        // Queued until the console is there; asked again, since a line may be cut by what stood in the shell.
        console.send(QUESTION);
        if console.wait_boot(Some(ASK_EVERY)).is_some() {
            return Ok(());
        }
        if let Some(code) = process.exit_code() {
            let error = crosvm_log::last_error(&spec.file(CROSVM_LOG));
            let error = error.map(|line| format!(": {line}")).unwrap_or_default();
            return Err(format!("crosvm ended with code {code}{error}"));
        }
    }
    Err(format!(
        "Android did not answer within {} s",
        ANSWER_WITHIN.as_secs()
    ))
}
