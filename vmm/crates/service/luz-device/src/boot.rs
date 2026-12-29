// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Boot progress of the guest (`vm.boot_progress`, ADR 0007).
//!
//! Stages come from the serial console (kernel and init messages, in order); the percentage is the stage's share of
//! the boot, moved on smoothly by the time elapsed against the device's previous boot (`boot.json`; a first boot is
//! longer: the OS disk is new and Android prepares its apps).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_control::protocol::types::vm::{BootProgress, BootStage};
use serde_json::{Value, json};

use crate::console::{BOOT_MARK, contains};

/// (stage, what the console prints when it is reached, percent of the boot at that point)
const STAGES: &[(BootStage, &[u8], u8)] = &[
    (BootStage::Vm, b"", 2),
    (BootStage::Kernel, b"Linux version", 5),
    (BootStage::Init, b"init first stage started", 12),
    (BootStage::System, b"init second stage started", 20),
    (BootStage::Zygote, b"starting service 'zygote'", 35),
    (BootStage::Graphics, b"starting service 'bootanim'", 50),
    (BootStage::Framework, b"sid=u:r:system_server", 62),
    (BootStage::Completed, BOOT_MARK, 100),
];
const FIRST_BOOT_MS: u64 = 45_000;
const BOOT_MS: u64 = 30_000;
pub const STATE: &str = "boot.json";
const REPORT_EVERY: Duration = Duration::from_millis(500);

/// Where the progress goes (the `vm.boot_progress` event).
pub type Publish = Arc<dyn Fn(BootProgress) + Send + Sync>;

struct State {
    index: usize,
    tail: Vec<u8>,
    stages_ms: BTreeMap<&'static str, u64>,
    publish: Option<Publish>,
}

pub struct Progress {
    path: PathBuf,
    started: Instant,
    expected_ms: u64,
    state: Mutex<State>,
}

/// The wire name of a stage (`boot.json` keys).
fn stage_name(stage: BootStage) -> &'static str {
    match stage {
        BootStage::Vm => "vm",
        BootStage::Kernel => "kernel",
        BootStage::Init => "init",
        BootStage::System => "system",
        BootStage::Zygote => "zygote",
        BootStage::Graphics => "graphics",
        BootStage::Framework => "framework",
        BootStage::Completed => "completed",
    }
}

impl Progress {
    pub fn new(device_dir: &Path, first_boot: bool) -> Arc<Progress> {
        let path = device_dir.join(STATE);
        let expected_ms =
            previous(&path).unwrap_or(if first_boot { FIRST_BOOT_MS } else { BOOT_MS });
        Arc::new(Progress {
            path,
            started: Instant::now(),
            expected_ms,
            state: Mutex::new(State {
                index: 0,
                tail: Vec::new(),
                stages_ms: BTreeMap::from([("vm", 0)]),
                publish: None,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    pub fn completed(&self) -> bool {
        self.lock().index == STAGES.len() - 1
    }

    /// A start that goes on from a saved state has nothing to boot.
    pub fn skip(&self) {
        self.lock().index = STAGES.len() - 1;
    }

    /// Console output: moves to the furthest stage whose message it holds.
    pub fn feed(&self, data: &[u8]) {
        let longest = STAGES
            .iter()
            .map(|(_, mark, _)| mark.len())
            .max()
            .unwrap_or(0);
        let publish = {
            let mut state = self.lock();
            let mut window = std::mem::take(&mut state.tail);
            window.extend_from_slice(data);
            let reached = (state.index + 1..STAGES.len())
                .filter(|index| contains(&window, STAGES[*index].1))
                .max()
                .unwrap_or(state.index);
            state.tail = window[window.len().saturating_sub(longest)..].to_vec();
            if reached == state.index {
                return;
            }
            state.index = reached;
            let elapsed = self.elapsed_ms();
            state
                .stages_ms
                .insert(stage_name(STAGES[reached].0), elapsed);
            if reached == STAGES.len() - 1 {
                self.save(&state.stages_ms, elapsed);
            }
            state.publish.clone()
        };
        if let Some(publish) = publish {
            publish(self.payload());
        }
    }

    /// The progress now.
    pub fn payload(&self) -> BootProgress {
        let index = self.lock().index;
        let elapsed_ms = self.elapsed_ms();
        let percent = if index == STAGES.len() - 1 {
            100
        } else {
            let (floor, ceiling) = (u64::from(STAGES[index].2), u64::from(STAGES[index + 1].2));
            let by_time = elapsed_ms * 100 / self.expected_ms.max(1);
            floor.max((ceiling - 1).min(by_time)) as u8
        };
        BootProgress {
            stage: STAGES[index].0,
            percent,
            elapsed_ms,
            expected_ms: self.expected_ms,
        }
    }

    /// Publishes the progress about twice a second (and on every stage) until the boot completes.
    pub fn start(self: &Arc<Progress>, publish: Publish) {
        self.lock().publish = Some(publish.clone());
        let progress = self.clone();
        let _ = thread::Builder::new()
            .name("boot-progress".into())
            .spawn(move || {
                while !progress.completed() {
                    publish(progress.payload());
                    thread::sleep(REPORT_EVERY);
                }
            });
    }

    fn save(&self, stages_ms: &BTreeMap<&'static str, u64>, boot_ms: u64) {
        let text = format!("{}\n", json!({"boot_ms": boot_ms, "stages_ms": stages_ms}));
        let _ = fs::write(&self.path, text);
    }
}

/// The device's previous boot length from `boot.json` (at least one second).
fn previous(path: &Path) -> Option<u64> {
    let text = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let boot_ms = value.get("boot_ms")?.as_f64()? as u64;
    (boot_ms >= 1000).then_some(boot_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_follow_the_console_and_the_boot_is_kept() {
        let dir = std::env::temp_dir().join(format!("luz-boot-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let progress = Progress::new(&dir, true);
        assert_eq!(progress.expected_ms, FIRST_BOOT_MS);
        assert_eq!(progress.payload().stage, BootStage::Vm);
        progress.feed(b"[0.0] Linux vers");
        progress.feed(b"ion 6.12 ... init first stage started");
        let now = progress.payload();
        assert_eq!(now.stage, BootStage::Init);
        assert!((12..20).contains(&now.percent));
        progress.feed(b"init: processing action (sys.boot_completed=1) from");
        assert_eq!(progress.payload().percent, 100);
        let kept: Value =
            serde_json::from_str(&fs::read_to_string(dir.join(STATE)).unwrap()).unwrap();
        assert!(kept["stages_ms"]["completed"].is_u64());
        assert!(
            kept["stages_ms"]["kernel"].is_null(),
            "the kernel stage was passed in one step"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_stage_is_published_and_the_percent_never_goes_back() {
        let dir = std::env::temp_dir().join(format!("luz-boot-stages-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(STATE), "{\"boot_ms\": 21500, \"stages_ms\": {}}\n").unwrap();
        let progress = Progress::new(&dir, false);
        assert_eq!(progress.expected_ms, 21_500, "the previous boot");
        let published = Arc::new(Mutex::new(Vec::new()));
        let sink = published.clone();
        progress.lock().publish = Some(Arc::new(move |payload| sink.lock().unwrap().push(payload)));
        let console: [&[u8]; 7] = [
            b"[0.0] Linux version 6.12",
            b"[1.0] init: init first ",
            b"stage started!\n",
            b"[2.6] init: init second stage started!\n",
            b"init: starting service 'zygote'...\n",
            b"init: starting service 'bootanim'...\n",
            b"Caller(pid=817,uid=1000,sid=u:r:system_server:s0)\n",
        ];
        for chunk in console {
            progress.feed(chunk);
        }
        let published = published.lock().unwrap();
        let stages: Vec<&str> = published.iter().map(|now| stage_name(now.stage)).collect();
        let expected = [
            "kernel",
            "init",
            "system",
            "zygote",
            "graphics",
            "framework",
        ];
        assert_eq!(stages, expected);
        assert!(
            published
                .windows(2)
                .all(|two| two[0].percent <= two[1].percent)
        );
        assert!((62..100).contains(&progress.payload().percent));
        fs::write(dir.join(STATE), "{\"boot_ms\": 900}").unwrap();
        assert_eq!(
            Progress::new(&dir, false).expected_ms,
            BOOT_MS,
            "not a boot's length"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
