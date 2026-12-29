// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The start of crosvm: what it needs of the disk and of the services, its boot or the saved state it goes on from.

use std::ffi::OsString;
use std::sync::Arc;
use std::time::Instant;

use luz_control::protocol::types::vm::VmRestored;
use luz_control::server::MethodTable;

use crate::assemble;
use crate::boot::Progress;
use crate::console::{Console, SERIAL_LOG};
use crate::log::Log;
use crate::pipe_thread::{DRAIN, PipeThread, copy_to_log};
use crate::run::{Services, each};
use crate::saved::resume::{Resume, note};
use crate::spec::DeviceSpec;
use crate::vm::{self, VmProcess};

pub(crate) struct Launched {
    pub process: Arc<VmProcess>,
    pub console: Arc<Console>,
    /// crosvm's arguments, without the state it went on from.
    pub arguments: Vec<OsString>,
    pub restored: Option<VmRestored>,
    pub at: Instant,
    /// The threads that write the guest's logs.
    pub guest_logs: Vec<PipeThread>,
}

/// crosvm ended: takes what its pipes still hold into the logs.
pub(crate) fn read_out(guest_logs: &[PipeThread], console: &Console) {
    let deadline = Instant::now() + DRAIN;
    for log in guest_logs {
        log.finish(deadline);
    }
    console.finish(deadline);
}

/// Reads hvc0 and hvc2 from the start of crosvm on.
fn guest_logs(spec: &DeviceSpec) -> Vec<PipeThread> {
    let copy =
        |(port, name): &(u32, &str)| copy_to_log(spec.pipe(&format!("hvc{port}")), spec.file(name));
    vm::GUEST_LOGS.iter().map(copy).collect()
}

/// Starts crosvm; returns once it runs and a saved state is loaded, before Android has booted.
pub(crate) fn launch(
    spec: &mut DeviceSpec,
    log: &Log,
    services: &Services,
    methods: &mut MethodTable,
    progress: &Arc<Progress>,
    started: Instant,
) -> Result<Launched, String> {
    let mut resume = Resume::find(spec);
    let arguments = prepare(spec, log, services, methods)?;
    let with_state = resume.with_state(spec, &arguments);
    let process = VmProcess::start(spec, with_state).map_err(|e| format!("crosvm: {e}"))?;
    let process = Arc::new(process);
    let at = Instant::now();
    let guest_logs = guest_logs(spec);
    let feed = progress.clone();
    let on_output = Box::new(move |data: &[u8]| feed.feed(data));
    let console = Console::until(
        resume.mark(),
        spec.pipe("ttyS0"),
        spec.file(SERIAL_LOG),
        Some(on_output),
    );
    log.info(&format!(
        "crosvm pid {}, adb 127.0.0.1:{}",
        process.pid(),
        spec.adb_port
    ));
    let restored = resume
        .settle(spec, &process, &console, started)
        .inspect_err(|_| read_out(&guest_logs, &console))?;
    note(log, progress, restored.as_ref());
    Ok(Launched {
        process,
        console,
        arguments,
        restored,
        at,
        guest_logs,
    })
}

/// Assembly and the services before crosvm; crosvm's arguments.
fn prepare(
    spec: &mut DeviceSpec,
    log: &Log,
    services: &Services,
    methods: &mut MethodTable,
) -> Result<Vec<OsString>, String> {
    let disk = assemble::os_disk(spec).map_err(|e| format!("OS disk: {e}"))?;
    let initrd = assemble::initrd(spec).map_err(|e| format!("initrd: {e}"))?;
    let cmdline = assemble::kernel_cmdline(spec).map_err(|e| format!("cmdline.txt: {e}"))?;
    let mut started = Ok(());
    each(services, |service| {
        if started.is_ok() {
            started = service.start(spec, log, methods);
        }
    });
    started?;
    vm::command(spec, &disk, &initrd, &cmdline)
}
