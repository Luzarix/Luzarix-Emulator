// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One device run: assemble, start the services and crosvm, serve LVMP on
//! `\\.\pipe\luzarix-vm-<uuid>`, announce the boot, end with the VM.
//!
//! The host services (HALs, agent, links, time, network stack: tasks R2 / R3) plug in as [`Service`]s; the graphics
//! choice as a [`GraphicsPolicy`].

use std::fs;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU8};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_control::protocol::Event;
use luz_control::protocol::types::common::Arch;
use luz_control::protocol::types::vm::{BootCompleted, StateChange, VmState};
use luz_control::server::{MethodTable, Server, ServerInfo, serve_pipe};

use crate::assemble::OS_DISK;
use crate::boot::Progress;
use crate::device::{Device, Notifier, PowerStatus, VideoStatus};
use crate::drawing::{Drawing, GraphicsPolicy, ProcessorOnly};
use crate::end;
use crate::exit;
use crate::handlers::{self, Probe};
use crate::launch::{launch, read_out};
use crate::log::Log;
use crate::run_before;
use crate::spec::DeviceSpec;

pub const BOARD: &str = "lvb-x86-64-minimal";
pub const SERVER: &str = concat!("luzvm/", env!("CARGO_PKG_VERSION"));
/// Events this runtime sends.
pub const EVENTS: &[&str] = &[
    "vm.state_changed",
    "vm.boot_completed",
    "vm.boot_progress",
    "agent.health_changed",
    "agent.clipboard_changed",
    "audio.changed",
    "display.changed",
    "vm.health_issue",
    "transfer.progress",
];

/// How long the clients have to take the last events before the runtime ends.
const LAST_EVENTS: Duration = Duration::from_secs(2);

/// A host service of the device. The hooks return soon: work that waits (for the guest, for a client) runs on the
/// service's own threads.
pub trait Service: Send {
    /// Before crosvm starts: serve the board's channels, add LVMP methods, set what crosvm must know in `spec`
    /// (`own_network`). An error stops the start.
    fn start(
        &mut self,
        spec: &mut DeviceSpec,
        log: &Log,
        methods: &mut MethodTable,
    ) -> Result<(), String>;
    /// Once the device runs (crosvm started; events go out through the device's notifier).
    fn attach(&mut self, _device: &Arc<Device>) {}
    /// After Android reported the boot complete.
    fn booted(&mut self, _device: &Arc<Device>) {}
    /// After crosvm ended.
    fn stop(&mut self) {}
}

pub(crate) type Services = Arc<Mutex<Vec<Box<dyn Service>>>>;

/// What the binary plugs into the run.
pub struct Hooks {
    pub graphics: Box<dyn GraphicsPolicy>,
    pub services: Vec<Box<dyn Service>>,
    pub probe: Option<Probe>,
    pub power: Option<PowerStatus>,
    pub video: Option<VideoStatus>,
}

impl Default for Hooks {
    fn default() -> Hooks {
        Hooks {
            graphics: Box::new(ProcessorOnly),
            services: Vec::new(),
            probe: None,
            power: None,
            video: None,
        }
    }
}

/// Writes `message` to the log and to the runtime's error output (`runtime.err`: the service's reason for a failed
/// start).
fn report(log: &Log, message: &str) {
    log.warn(message);
    let _ = writeln!(std::io::stderr(), "{message}");
}

pub(crate) fn each(services: &Services, action: impl FnMut(&mut Box<dyn Service>)) {
    services
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter_mut()
        .for_each(action);
}

/// Runs the device until crosvm ends; the process exit code.
pub fn run(mut spec: DeviceSpec, hooks: Hooks) -> i32 {
    let _ = fs::create_dir_all(&spec.device_dir);
    let log = Log::new(&spec.device_dir, &spec.uuid);
    exit::clear(&spec.device_dir);
    run_before::wait_until_gone(&spec, &log);
    let started = Instant::now();
    let progress = Progress::new(&spec.device_dir, !spec.file(OS_DISK).exists());
    let drawing = match choose_graphics(&mut spec, hooks.graphics.as_ref(), &log) {
        Ok(drawing) => drawing,
        Err(error) => {
            report(&log, &format!("graphics: {error}"));
            return 2;
        }
    };
    let services: Services = Arc::new(Mutex::new(hooks.services));
    let mut methods = MethodTable::new();
    let launching = launch(&mut spec, &log, &services, &mut methods, &progress, started);
    let launched = match launching {
        Ok(launched) => launched,
        Err(error) => {
            report(&log, &error);
            each(&services, |service| service.stop());
            return 2;
        }
    };
    let device = Arc::new(Device {
        spec,
        log,
        process: launched.process,
        console: launched.console,
        drawing,
        notifier: Notifier::default(),
        stopping: Arc::new(AtomicBool::new(false)),
        started,
        power: hooks.power,
        video: hooks.video,
        stop_actions: Mutex::default(),
        turns: AtomicU8::new(0),
        arguments: launched.arguments,
        restored: launched.restored,
        keepers: Mutex::default(),
        saving: Mutex::default(),
        stands_still: AtomicBool::new(false),
    });
    serve(&device, &services, methods, hooks.probe, &progress);
    let code = device.process.wait();
    // The kernel's last lines may still be in the pipes.
    read_out(&launched.guest_logs, &device.console);
    // `vm.suspend` ends crosvm and then finishes the state.
    drop(device.saving.lock());
    each(&services, |service| service.stop());
    let code = end::report(&device, hooks.graphics.as_ref(), launched.at, code);
    device.notifier.drain(LAST_EVENTS);
    code
}

/// The graphics mode of this start, written into the spec.
fn choose_graphics(
    spec: &mut DeviceSpec,
    policy: &dyn GraphicsPolicy,
    log: &Log,
) -> Result<Drawing, String> {
    let drawing = policy.resolve(spec)?;
    spec.graphics = drawing.mode;
    spec.gpu_index = drawing.gpu_index;
    let fallback = drawing
        .status
        .fallback
        .as_deref()
        .map(|f| format!("; the GPU was not used: {f}"));
    log.info(&format!(
        "graphics: {} ({}){}",
        drawing.mode.name(),
        drawing.status.reason,
        fallback.unwrap_or_default()
    ));
    Ok(drawing)
}

/// The LVMP server, the boot progress and the boot announcement.
fn serve(
    device: &Arc<Device>,
    services: &Services,
    mut methods: MethodTable,
    probe: Option<Probe>,
    progress: &Arc<Progress>,
) {
    handlers::add(&mut methods, device, probe);
    let server = Server::new(
        ServerInfo::new(SERVER, BOARD, Arch::X86_64, EVENTS),
        methods,
    );
    device.notifier.attach(server.clone());
    if let Err(error) = serve_pipe(&server, &device.spec.lvmp_pipe()) {
        report(
            &device.log,
            &format!("LVMP endpoint {}: {error}", device.spec.lvmp_pipe()),
        );
        device.kill();
        return;
    }
    each(services, |service| service.attach(device));
    let notifier = device.notifier.clone();
    progress.start(Arc::new(move |payload| {
        notifier.notify(Event::VmBootProgress(payload))
    }));
    let (announcing, services) = (device.clone(), services.clone());
    let _ = thread::Builder::new()
        .name("boot-announce".into())
        .spawn(move || announce_boot(&announcing, &services));
}

fn announce_boot(device: &Arc<Device>, services: &Services) {
    let boot = loop {
        if let Some(boot) = device.console.wait_boot(Some(Duration::from_secs(1))) {
            break boot;
        }
        if !device.process.running() {
            return;
        }
    };
    let resumed = device.restored.as_ref().is_some_and(|state| state.resumed);
    let what = if resumed {
        "Android went on"
    } else {
        "boot completed"
    };
    device
        .log
        .info(&format!("{what} in {:.1} s", boot.as_secs_f64()));
    let key = device.spec.adb_public_key.trim();
    // Without root the console cannot write it: a service gives it to the agent (ADR 0030).
    if !key.is_empty() && device.spec.root {
        let keys = "/data/misc/adb/adb_keys";
        let head: String = key.chars().take(64).collect();
        device.console.send(&format!(
            "su 0 sh -c 'grep -qF \"{head}\" {keys} 2>/dev/null || echo {key} >> {keys}; chmod 640 {keys}'"
        ));
    }
    device.notifier.notify(Event::VmStateChanged(StateChange {
        state: VmState::Running,
        reason: Some("sys.boot_completed".into()),
    }));
    let boot_ms = u64::try_from(boot.as_millis()).unwrap_or(u64::MAX);
    device
        .notifier
        .notify(Event::VmBootCompleted(BootCompleted { boot_ms }));
    each(services, |service| service.booted(device));
}
