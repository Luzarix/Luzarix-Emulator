// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Running devices: start, adopt after a service restart, stop, kill, LVMP calls. One watch thread per
//! device follows its runtime (`watch.rs`); reports go to a `Reporter`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use luz_api::types::devices::{DeviceNotice, DeviceState, Restart, StateChange, StopCause};
use luz_library::ids::now_ms;
use luz_library::records::LiveState;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lvmp::{CallError, Lvmp};
pub use crate::report::{EndHandler, FrozenHandler, Reporter};
use crate::runtime::{Launch, Runtime};
use crate::watch;

/// `run.json` in the device folder while its runtime runs: how a restarted service finds it again.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RunFile {
    pid: u32,
    started_by: String,
    started_at_ms: u64,
}

const RUN_FILE: &str = "run.json";
pub(crate) const STOP_GRACE: Duration = Duration::from_secs(5);

/// Why a lifecycle call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The device's state does not allow it.
    State(String),
    /// The runtime could not start it.
    Launch(String),
}

pub(crate) struct Session {
    pub id: String,
    pub pid: u32,
    pub device_dir: PathBuf,
    pub live: Mutex<LiveState>,
    pub lvmp: Mutex<Option<Arc<Lvmp>>>,
    /// The client that asked for the stop, while stopping.
    pub stop_by: Mutex<Option<String>>,
    /// Why the service itself ends the runtime (a device that does not respond, ADR 0046).
    pub forced: Mutex<Option<StopCause>>,
}

pub struct Supervisor {
    pub(crate) runtime: Arc<dyn Runtime>,
    pub(crate) reporter: Arc<dyn Reporter>,
    pub(crate) sessions: Mutex<HashMap<String, Arc<Session>>>,
    /// The final state of devices that stopped since the service started (last boot, last error).
    pub(crate) history: Mutex<HashMap<String, LiveState>>,
    pub(crate) on_end: Mutex<Option<Arc<EndHandler>>>,
    pub(crate) on_frozen: Mutex<Option<Arc<FrozenHandler>>>,
}

impl Supervisor {
    pub fn new(runtime: Arc<dyn Runtime>, reporter: Arc<dyn Reporter>) -> Arc<Supervisor> {
        Arc::new(Supervisor {
            runtime,
            reporter,
            sessions: Mutex::default(),
            history: Mutex::default(),
            on_end: Mutex::default(),
            on_frozen: Mutex::default(),
        })
    }

    /// Who is told when a device ends on its own for a known cause (the service's restarts, ADR 0021).
    pub fn set_end_handler(&self, handler: Arc<EndHandler>) {
        if let Ok(mut slot) = self.on_end.lock() {
            *slot = Some(handler);
        }
    }

    /// Who is told that a running device stopped answering (`not_responding`, ADR 0046).
    pub fn set_frozen_handler(&self, handler: Arc<FrozenHandler>) {
        if let Ok(mut slot) = self.on_frozen.lock() {
            *slot = Some(handler);
        }
    }

    pub fn runtime(&self) -> &Arc<dyn Runtime> {
        &self.runtime
    }

    /// The live state of a device; stopped ones keep their last boot time and error.
    pub fn live(&self, id: &str) -> LiveState {
        if let Some(session) = self.session(id) {
            return session
                .live
                .lock()
                .map(|live| live.clone())
                .unwrap_or_else(|_| LiveState::stopped());
        }
        self.history
            .lock()
            .ok()
            .and_then(|history| history.get(id).cloned())
            .unwrap_or_else(LiveState::stopped)
    }

    /// Puts a notice on the running instance; it goes with it.
    pub fn note(&self, id: &str, notice: DeviceNotice) {
        if let Some(session) = self.session(id)
            && let Ok(mut live) = session.live.lock()
        {
            live.notices.retain(|known| known.kind != notice.kind);
            live.notices.push(notice);
        }
    }

    /// Ids of the devices that run (any state but stopped).
    pub fn running(&self) -> Vec<String> {
        self.sessions
            .lock()
            .map(|s| s.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Starts a device for the client `by`; returns once its runtime process runs. With `restart` the service
    /// starts it on its own (ADR 0021): `by` is still the client that started it first, the event has no `by`.
    pub fn start(
        self: &Arc<Self>,
        launch: &Launch,
        by: &str,
        restart: Option<Restart>,
    ) -> Result<(), RunError> {
        let id = launch.record.id.clone();
        if self.session(&id).is_some() {
            return Err(RunError::State("the device is already running".into()));
        }
        let _ = fs::remove_file(launch.device_dir.join(crate::runtime::EXIT_FILE));
        let pid = self.runtime.launch(launch).map_err(RunError::Launch)?;
        let run = RunFile {
            pid,
            started_by: by.into(),
            started_at_ms: now_ms(),
        };
        let _ = fs::write(launch.device_dir.join(RUN_FILE), json!(run).to_string());
        self.begin(
            &id,
            pid,
            launch.device_dir.clone(),
            by,
            DeviceState::Starting,
            restart,
        );
        Ok(())
    }

    /// Takes over a device whose runtime outlived an earlier service; false when nothing runs there.
    pub fn adopt(self: &Arc<Self>, id: &str, device_dir: &Path) -> bool {
        let run: Option<RunFile> = fs::read_to_string(device_dir.join(RUN_FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok());
        match run {
            Some(run) if self.runtime.alive(run.pid) => {
                self.begin(
                    id,
                    run.pid,
                    device_dir.to_path_buf(),
                    &run.started_by,
                    DeviceState::Booting,
                    None,
                );
                true
            }
            _ => {
                let _ = fs::remove_file(device_dir.join(RUN_FILE));
                false
            }
        }
    }

    fn begin(
        self: &Arc<Self>,
        id: &str,
        pid: u32,
        device_dir: PathBuf,
        by: &str,
        state: DeviceState,
        restart: Option<Restart>,
    ) {
        if let Ok(mut history) = self.history.lock() {
            history.remove(id);
        }
        let live = LiveState {
            state,
            started_by: Some(by.into()),
            ..LiveState::stopped()
        };
        let session = Arc::new(Session {
            id: id.into(),
            pid,
            device_dir,
            live: Mutex::new(live),
            lvmp: Mutex::new(None),
            stop_by: Mutex::new(None),
            forced: Mutex::new(None),
        });
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.insert(id.into(), session.clone());
        }
        self.reporter.state(StateChange {
            device: id.into(),
            state,
            by: restart.is_none().then(|| by.into()),
            boot_ms: None,
            error: None,
            cause: None,
            restart,
        });
        let supervisor = self.clone();
        let _ = thread::Builder::new()
            .name(format!("device-{id}"))
            .spawn(move || watch::watch(&supervisor, &session));
    }

    /// One LVMP call to a running device.
    pub fn call(
        &self,
        id: &str,
        method: &str,
        params: Option<Value>,
        request_id: Option<&str>,
        timeout: Duration,
    ) -> Result<Value, CallError> {
        let not_running = || CallError {
            kind: "vm_state".into(),
            message: "the device is not running".into(),
            error: None,
        };
        let session = self.session(id).ok_or_else(not_running)?;
        let lvmp = session
            .lvmp
            .lock()
            .ok()
            .and_then(|lvmp| lvmp.clone())
            .ok_or_else(not_running)?;
        lvmp.call(method, params, request_id, timeout)
    }

    /// The LVMP versions a running device speaks (its `session.hello`), or `None` when it is not reachable.
    pub fn lvmp_versions(&self, id: &str) -> Option<Vec<String>> {
        let session = self.session(id)?;
        let lvmp = session.lvmp.lock().ok()?.clone()?;
        let version = lvmp.hello["version"].as_str()?.to_string();
        Some(vec![version])
    }

    pub(crate) fn session(&self, id: &str) -> Option<Arc<Session>> {
        self.sessions.lock().ok()?.get(id).cloned()
    }

    pub(crate) fn finish(&self, session: &Session) {
        let _ = fs::remove_file(session.device_dir.join(RUN_FILE));
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(&session.id);
        }
    }
}

#[path = "supervisor_end.rs"]
mod end;
