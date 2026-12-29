// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What runs a device: `luzvm` (ADR 0027); tests have one of their own. Clients never notice which (ADR 0010).

use std::fs;
use std::path::{Path, PathBuf};

use luz_api::types::devices::StopCause;
use luz_api::types::host::HostGpu;
use luz_api::types::proxies::ProxyCheck;
use luz_api::types::session::Problem;
use luz_api::types::snapshots::SnapshotInfo;
use luz_library::images::Image;
use luz_library::records::DeviceRecord;

use crate::proxy_check::{CheckError, Question};
use crate::settling::Settling;

/// Android's log in the device folder, from the start of the VM on.
pub(crate) const DEVICE_LOG: &str = "logcat.log";

/// Everything a runtime needs to start one device.
pub struct Launch<'a> {
    pub record: &'a DeviceRecord,
    pub image: &'a Image,
    pub device_dir: PathBuf,
    /// Images of the device's layers, lowest first (ADR 0012).
    pub layers: Vec<PathBuf>,
    /// Boot a suspended device instead of going on (ADR 0040).
    pub cold: bool,
    /// The address, with its password, of the proxy of the list that the configuration names (ADR 0049); it goes into no
    /// file.
    pub proxy: Option<String>,
    /// What the last check of that proxy found (ADR 0053).
    pub exit: Option<ProxyCheck>,
}

/// What `Runtime::snapshot` does with a device that is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotAction {
    Save,
    Load,
}

/// Fails with what `problems` lists; nothing to list is ready.
pub(crate) fn ready(problems: &[Problem]) -> Result<(), String> {
    if problems.is_empty() {
        return Ok(());
    }
    let messages: Vec<&str> = problems.iter().map(|p| p.message.as_str()).collect();
    Err(messages.join("; "))
}

pub trait Runtime: Send + Sync {
    /// Name for `service.info` (`luzvm`).
    fn name(&self) -> &'static str;

    /// What is missing for devices to start; empty when ready.
    fn problems(&self) -> Vec<Problem>;

    /// Starts the device's runtime process; returns its process id.
    fn launch(&self, launch: &Launch) -> Result<u32, String>;

    /// Whether the process `pid` still runs.
    fn alive(&self, pid: u32) -> bool;

    /// Ends the process `pid` and every process it started.
    fn kill(&self, pid: u32);

    /// The device's LVMP endpoint (named pipe or socket).
    fn endpoint(&self, device_id: &str) -> String;

    /// Why a runtime that ended on its own failed: the last lines of its error output.
    fn last_error(&self, device_dir: &Path) -> Option<String>;

    /// The known cause of an end on its own (ADR 0021), from `exit.json` of the device folder, and whether
    /// Android had booted.
    fn end_cause(&self, device_dir: &Path) -> Option<(StopCause, bool)> {
        read_end_cause(device_dir)
    }

    /// Copies a stopped device's disks into a new device folder; the copy gets its own identity at its first
    /// boot (Wi-Fi name, SIM, battery, sensors, place, Android ID, serial).
    fn clone_disks(&self, source_dir: &Path, target_dir: &Path) -> Result<(), String>;

    /// Saves a device that is off under `name`, or puts that snapshot back into it (ADR 0040).
    fn snapshot(
        &self,
        _action: SnapshotAction,
        _device_dir: &Path,
        _name: &str,
    ) -> Result<SnapshotInfo, String> {
        Err(format!(
            "the device runtime {} has no snapshots",
            self.name()
        ))
    }

    /// The size of Android's log, in bytes: its growth tells how busy it is (`settling`); it shrinks when the log is
    /// turned at its bound.
    fn logged(&self, device_dir: &Path) -> u64 {
        fs::metadata(device_dir.join(DEVICE_LOG)).map_or(0, |meta| meta.len())
    }

    /// When Android counts as done with the work of its first start (ADR 0029).
    fn settling(&self) -> Settling {
        Settling::default()
    }

    /// What `auto` graphics gives on this host (ADR 0018): the runtime pack carries the GPU backend, so it checks.
    /// `refresh` runs the functional check again instead of taking the kept result.
    fn graphics_check(&self, refresh: bool) -> Result<HostGpu, String>;

    /// Whether a device would reach the internet through a proxy (ADR 0049), and what sites see of it: the runtime pack's
    /// `luz-net`, which carries the devices, checks it.
    fn check_proxy(&self, question: &Question) -> Result<ProxyCheck, CheckError>;
}

/// `exit.json` the runtime writes when the VM ended on its own for a known cause: `{reason, detail, booted, at_ms}`.
pub const EXIT_FILE: &str = "exit.json";

/// The cause in `exit.json` and whether the device had booted; `None` without the file or for an unknown reason.
pub fn read_end_cause(device_dir: &Path) -> Option<(StopCause, bool)> {
    let text = fs::read_to_string(device_dir.join(EXIT_FILE)).ok()?;
    let end: serde_json::Value = serde_json::from_str(&text).ok()?;
    let cause = serde_json::from_value(end["reason"].clone()).ok()?;
    Some((cause, end["booted"].as_bool().unwrap_or(false)))
}
