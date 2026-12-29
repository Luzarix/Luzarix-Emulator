// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The files of a recording, against a stand-in of the agent.

use std::sync::atomic::{AtomicU64, Ordering};

use luz_agent::{Agent, AgentError};

use super::*;

/// Its recording is complete when the host has noted its side four times, however long a busy computer takes for that;
/// its clock is a minute further at every question. Reading fails when `broken`.
#[derive(Default)]
struct Guest {
    asked: AtomicU64,
    noted: AtomicU64,
    broken: bool,
}

impl Agent for Guest {
    fn call(&self, method: &str, _params: Value, _timeout: Duration) -> Result<Value, AgentError> {
        match method {
            "trace.state" => {
                let minutes = self.asked.fetch_add(1, Ordering::Relaxed) + 1;
                let done = self.noted.load(Ordering::Relaxed) > 3;
                Ok(json!({"done": done, "boot_ns": minutes * 60_000_000_000}))
            }
            "trace.read" if self.broken => Err(AgentError::unavailable("gone")),
            "trace.read" => Ok(json!({"data": "Zm9vYmFy", "eof": true})),
            _ => Ok(json!({"session": 1, "boot_ns": 1_000_000_000_u64})),
        }
    }
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let name = format!("luzvm-trace-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        Folder(path)
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fill(files: &Files, guest: &Guest, stopping: &Signal) -> Result<u64, ErrorObject> {
    let recording = Recording::begin(guest, Duration::from_secs(1), &json!([])).unwrap();
    files.fill(&recording, stopping, &|| {
        guest.noted.fetch_add(1, Ordering::Relaxed);
        json!({"frames": 5})
    })
}

#[test]
fn both_sides_have_the_guests_time() {
    let folder = Folder::new("both");
    let files = Files::new(&folder.0).unwrap();
    assert_eq!(fill(&files, &Guest::default(), &Signal::new()).unwrap(), 6);
    assert_eq!(fs::read(&files.trace).unwrap(), b"foobar");
    let host = fs::read_to_string(&files.host).unwrap();
    let lines: Vec<Value> = host
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(lines.len() > 3, "{host}");
    assert!(lines.iter().all(|line| line["frames"] == 5));
    let times: Vec<u64> = lines
        .iter()
        .map(|line| line["boot_ns"].as_u64().unwrap())
        .collect();
    assert!(times.is_sorted() && times[0] >= 1_000_000_000, "{times:?}");
}

#[test]
fn what_fails_leaves_no_files() {
    let folder = Folder::new("fails");
    let files = Files::new(&folder.0).unwrap();
    let broken = Guest {
        broken: true,
        ..Guest::default()
    };
    let error = fill(&files, &broken, &Signal::new()).unwrap_err();
    assert_eq!(error.data.kind, ErrorKind::GuestUnavailable);
    let stopping = Signal::new();
    stopping.set();
    let error = fill(&files, &Guest::default(), &stopping).unwrap_err();
    assert_eq!(error.data.kind, ErrorKind::VmState);
    assert!(folder.names().is_empty());
}

#[test]
fn the_newest_recordings_stay() {
    let folder = Folder::new("newest");
    fs::create_dir_all(&folder.0).unwrap();
    for made in [900, 1000, 1100, 1200] {
        for kind in ["perfetto-trace", "host.jsonl"] {
            fs::write(folder.0.join(format!("{made}.{kind}")), "").unwrap();
        }
    }
    fs::write(folder.0.join("notes.txt"), "").unwrap();
    let files = Files::new(&folder.0).unwrap();
    fs::write(&files.trace, "").unwrap();
    let names = folder.names();
    assert_eq!(names.len(), 6, "{names:?}");
    assert!(
        names
            .iter()
            .all(|name| !name.starts_with("900") && !name.starts_with("1000."))
    );
}
