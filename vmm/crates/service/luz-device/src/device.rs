// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What one running device shares between the run, its LVMP handlers and the services: the spec, the log, crosvm,
//! the console and the event sink.

use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_control::protocol::Event;
use luz_control::protocol::types::vm::{VmPower, VmRestored, VmState, VmStatusResult, VmVideo};
use luz_control::server::Server;

use crate::console::Console;
use crate::drawing::Drawing;
use crate::log::Log;
use crate::saved::KeepsState;
use crate::spec::DeviceSpec;
use crate::vm::VmProcess;

/// Default of `vm.shutdown` `timeout_ms`.
pub const SHUTDOWN_TIMEOUT_MS: u32 = 15_000;

/// How long the guest's shell has to come back to its prompt.
const CLEARED: Duration = Duration::from_millis(200);
/// A guest that did not start its power-off by then is asked again.
const ASK_AGAIN: Duration = Duration::from_secs(10);

/// The console's shell may power Android off by itself; without root it has to (ADR 0030).
fn power_off(root: bool) -> &'static str {
    if root { "su 0 reboot -p" } else { "reboot -p" }
}

/// Sends LVMP events once the server runs; events before that are dropped.
#[derive(Clone, Default)]
pub struct Notifier {
    server: Arc<OnceLock<Server>>,
}

impl Notifier {
    pub fn attach(&self, server: Server) {
        let _ = self.server.set(server);
    }

    pub fn notify(&self, event: Event) {
        if let Some(server) = self.server.get() {
            server.notify(event);
        }
    }

    /// Waits up to `timeout` until the clients have the last events and replies: the process ends next.
    pub fn drain(&self, timeout: Duration) {
        if let Some(server) = self.server.get() {
            server.drain(timeout);
        }
    }
}

/// A hook that reports the render rate's power state (`vm.status` `power`; task R3).
pub type PowerStatus = Arc<dyn Fn() -> Option<VmPower> + Send + Sync>;

/// A hook that reports what the host decodes for the device's apps (`vm.status` `video`).
pub type VideoStatus = Arc<dyn Fn() -> Option<VmVideo> + Send + Sync>;

/// What a service does once a client asked the device to stop.
pub type StopAction = Box<dyn FnOnce() + Send>;

/// One running device.
pub struct Device {
    pub spec: DeviceSpec,
    pub log: Log,
    pub process: Arc<VmProcess>,
    pub console: Arc<Console>,
    pub drawing: Drawing,
    pub notifier: Notifier,
    /// Set by `vm.shutdown` / `vm.kill`: the VM ends because a client asked.
    pub stopping: Arc<AtomicBool>,
    pub started: Instant,
    pub power: Option<PowerStatus>,
    pub video: Option<VideoStatus>,
    pub stop_actions: Mutex<Vec<StopAction>>,
    /// Quarter turns of the picture on the panel (`display.rs`).
    pub turns: AtomicU8,
    /// crosvm's arguments, without the state it went on from.
    pub arguments: Vec<OsString>,
    /// What became of the saved state this start found (ADR 0040).
    pub restored: Option<VmRestored>,
    /// Services that go on with the same Android from a saved state.
    pub keepers: Mutex<Vec<Box<dyn KeepsState>>>,
    /// Held while a state is saved: the runtime does not end before it is whole.
    pub saving: Mutex<()>,
    /// The machine stands still while it is saved: nobody in it can answer, and its silence means nothing.
    pub(crate) stands_still: AtomicBool,
}

impl Device {
    /// `vm.status`.
    pub fn status(&self) -> VmStatusResult {
        let running = self.process.running();
        let booted = self.console.booted();
        let state = match (running, booted) {
            (true, true) => VmState::Running,
            (true, false) => VmState::Booting,
            (false, _) => VmState::Stopped,
        };
        VmStatusResult {
            state,
            uptime_ms: u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            boot_completed: booted,
            adb_port: Some(self.spec.adb_port),
            pid: self.process.pid(),
            graphics: Some(self.drawing.status.clone()),
            power: self.power.as_ref().and_then(|status| status()),
            video: self.video.as_ref().and_then(|status| status()),
            restored: self.restored.clone(),
        }
    }

    /// The machine is being written to a file and nobody in it can answer.
    pub fn stands_still(&self) -> bool {
        self.stands_still.load(Ordering::SeqCst)
    }

    /// `keeper` takes part when the running Android is saved.
    pub fn keep_with(&self, keeper: Box<dyn KeepsState>) {
        self.keepers().push(keeper);
    }

    pub(crate) fn keepers(&self) -> MutexGuard<'_, Vec<Box<dyn KeepsState>>> {
        self.keepers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks Android to power off; crosvm is stopped hard after `timeout_ms`.
    pub fn shutdown(&self, timeout_ms: u32) {
        self.ask_to_stop();
        let (process, console) = (self.process.clone(), self.console.clone());
        let command = power_off(self.spec.root);
        let _ = thread::Builder::new()
            .name("shutdown-timer".into())
            .spawn(move || {
                let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
                let mut ask_at = Instant::now();
                while process.running() && Instant::now() < deadline {
                    if Instant::now() >= ask_at {
                        console.clear_line();
                        thread::sleep(CLEARED);
                        console.send(command);
                        ask_at = Instant::now() + ASK_AGAIN;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                process.stop();
            });
    }

    /// Stops crosvm now.
    pub fn kill(&self) {
        self.ask_to_stop();
        self.process.stop();
    }

    /// Runs `action` when a client asks the device to stop (`vm.shutdown`, `vm.kill`); at once when one did.
    pub fn when_stopping(&self, action: StopAction) {
        self.actions().push(action);
        if self.stopping() {
            self.run_stop_actions();
        }
    }

    fn actions(&self) -> MutexGuard<'_, Vec<StopAction>> {
        self.stop_actions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn ask_to_stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        self.run_stop_actions();
    }

    fn run_stop_actions(&self) {
        let actions = std::mem::take(&mut *self.actions());
        for action in actions {
            action();
        }
    }

    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }
}
