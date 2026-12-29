// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Device records: `<data>/devices/<id>/record.json`, the lasting part of a device (`DeviceInfo` without its
//! live state). The same folder is the device's runtime folder (OS disk, logs, the runtime's state files).

use std::fs;
use std::io;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use luz_api::types::common::{DeviceName, Labels};
use luz_api::types::devices::{
    BootProgress, DeviceInfo, DeviceNotice, DeviceState, HealthIssue, VmGraphics, VmRestored,
};
use luz_config::config::DeviceConfig;
use serde::{Deserialize, Serialize};

use crate::absent_values;
use crate::migrate;
use crate::paths::DataDirs;

const RECORD: &str = "record.json";
/// How long a removal waits for files a just-stopped device's processes still hold.
const REMOVE_WAIT: Duration = Duration::from_secs(10);
/// Health entries a device keeps (`DeviceInfo.health`).
pub const HEALTH_LIMIT: usize = 32;

/// What the service keeps about a device between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceRecord {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Labels::is_empty")]
    pub labels: Labels,
    pub creator: String,
    pub created_at_ms: u64,
    pub config: DeviceConfig,
    pub adb_port: u16,
    /// Made from the image's prepared disk (ADR 0029).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prepared: bool,
}

/// The live part of a device, owned by the supervisor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveState {
    pub state: DeviceState,
    pub started_by: Option<String>,
    pub progress: Option<BootProgress>,
    pub boot_ms: Option<u64>,
    pub error: Option<String>,
    /// Trouble inside Android, the most recent first (one entry per kind and process).
    pub health: Vec<HealthIssue>,
    /// How the instance draws (ADR 0018), once its runtime reported it.
    pub graphics: Option<VmGraphics>,
    /// What a person should know about the instance (ADR 0046).
    pub notices: Vec<DeviceNotice>,
    /// What became of the saved state its start found (ADR 0040).
    pub restored: Option<VmRestored>,
}

impl LiveState {
    pub fn stopped() -> LiveState {
        LiveState {
            state: DeviceState::Stopped,
            started_by: None,
            progress: None,
            boot_ms: None,
            error: None,
            health: Vec::new(),
            graphics: None,
            notices: Vec::new(),
            restored: None,
        }
    }

    /// Takes the newest count of one kind of trouble of one process; at most `HEALTH_LIMIT` entries.
    pub fn note_health(&mut self, issue: HealthIssue) {
        self.health
            .retain(|known| known.kind != issue.kind || known.process != issue.process);
        self.health.insert(0, issue);
        self.health.truncate(HEALTH_LIMIT);
    }

    pub fn is_stopped(&self) -> bool {
        self.state == DeviceState::Stopped
    }
}

impl DeviceRecord {
    /// The device as clients see it.
    pub fn info(&self, live: &LiveState) -> DeviceInfo {
        DeviceInfo {
            id: self.id.clone(),
            name: DeviceName(self.name.clone()),
            labels: self.labels.clone(),
            creator: self.creator.clone(),
            created_at_ms: self.created_at_ms,
            config: self.config.clone(),
            state: live.state,
            adb_port: self.adb_port,
            started_by: live.started_by.clone(),
            progress: live.progress.clone(),
            boot_ms: live.boot_ms,
            error: live.error.clone(),
            health: live.health.clone(),
            graphics: live.graphics.clone(),
            prepared: self.prepared,
            notices: live.notices.clone(),
            // Its folder tells (`luz-server`, `Service::info`).
            suspended: false,
            restored: live.restored.clone(),
        }
    }
}

/// Every device in the data folder, oldest first. A folder with only the Emulator Manager's `manager.json`
/// gets its record written from it once (the manager keeps its own file until it becomes a client).
pub fn load_all(dirs: &DataDirs) -> Vec<DeviceRecord> {
    let mut records: Vec<DeviceRecord> = fs::read_dir(dirs.devices())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| read_or_migrate(&entry.path()))
        .collect();
    records.sort_by_key(|record| record.created_at_ms);
    // A folder that cannot be written now gets it at the next start; the devices run with the values either way.
    let _ = absent_values::keep(dirs, &mut records);
    records
}

fn read_or_migrate(folder: &Path) -> Option<DeviceRecord> {
    if let Ok(text) = fs::read_to_string(folder.join(RECORD)) {
        return serde_json::from_str(&text).ok();
    }
    let record = migrate::from_manager(folder)?;
    write(folder, &record).ok()?;
    Some(record)
}

/// Writes the record (to a temporary file first, then renamed over the old one).
pub fn save(dirs: &DataDirs, record: &DeviceRecord) -> io::Result<()> {
    let folder = dirs.device(&record.id);
    fs::create_dir_all(&folder)?;
    write(&folder, record)
}

fn write(folder: &Path, record: &DeviceRecord) -> io::Result<()> {
    let text = serde_json::to_string_pretty(record).map_err(io::Error::other)?;
    let temporary = folder.join("record.json.part");
    fs::write(&temporary, text)?;
    fs::rename(temporary, folder.join(RECORD))
}

/// Deletes the device's folder: record, disks, logs. A device stopped a moment ago can hold a file a moment longer
/// (its processes' handles close after they exit, slower on a busy host): a sharing violation is retried for
/// `REMOVE_WAIT`.
pub fn remove(dirs: &DataDirs, id: &str) -> io::Result<()> {
    remove_folder(&dirs.device(id), REMOVE_WAIT)
}

pub(crate) fn remove_folder(folder: &Path, wait: Duration) -> io::Result<()> {
    let deadline = Instant::now() + wait;
    loop {
        match fs::remove_dir_all(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) if in_use(&error) && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(200));
            }
            other => return other,
        }
    }
}

/// Windows' `ERROR_SHARING_VIOLATION`: another process has the file open.
fn in_use(error: &io::Error) -> bool {
    cfg!(windows) && error.raw_os_error() == Some(32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn removal_waits_for_a_file_still_open() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = std::env::temp_dir().join(format!("luz-remove-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("crosvm.log");
        fs::write(&file, b"log").unwrap();
        // Opened without sharing, as a process that has not exited yet; closed 600 ms after the first removal gave up
        // (on a busy disk that one alone takes seconds).
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();
        let (gave_up, closing) = std::sync::mpsc::channel::<()>();
        let closer = thread::spawn(move || {
            let _ = closing.recv();
            thread::sleep(Duration::from_millis(600));
            drop(held);
        });
        assert!(remove_folder(&folder, Duration::ZERO).is_err());
        gave_up.send(()).unwrap();
        remove_folder(&folder, Duration::from_secs(30)).unwrap();
        assert!(!folder.exists());
        closer.join().unwrap();
    }

    fn config() -> DeviceConfig {
        serde_json::from_str(r#"{"luz_config":"1.1","profile":"testing","image":{"id":"img"}}"#)
            .unwrap()
    }

    #[test]
    fn records_round_trip_and_go() {
        let root = std::env::temp_dir().join(format!("luz-library-records-{}", std::process::id()));
        let dirs = DataDirs::under(&root);
        let record = DeviceRecord {
            id: "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35".into(),
            name: "Phone 1".into(),
            labels: Labels::new(),
            creator: "luzctl".into(),
            created_at_ms: 1,
            config: config(),
            adb_port: 7100,
            prepared: false,
        };
        assert!(load_all(&dirs).is_empty());
        save(&dirs, &record).unwrap();
        assert_eq!(load_all(&dirs), vec![record.clone()]);
        let info = record.info(&LiveState::stopped());
        assert_eq!(info.state, DeviceState::Stopped);
        remove(&dirs, &record.id).unwrap();
        assert!(load_all(&dirs).is_empty());
        remove(&dirs, &record.id).unwrap();
        fs::remove_dir_all(root).ok();
    }
}
