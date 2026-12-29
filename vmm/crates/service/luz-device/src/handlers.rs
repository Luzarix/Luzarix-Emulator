// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The device's own LVMP methods: `vm.status`, `vm.shutdown`, `vm.kill`, `display.info`,
//! `display.configure`, `display.frames`, `probe`, and those about saved states (`saved`). The services add theirs to
//! the same table (`run::Service`).

use std::sync::Arc;

use luz_control::protocol::ErrorObject;
use luz_control::protocol::types::common::{DisplaySelector, Empty};
use luz_control::protocol::types::display::{DisplayConfig, DisplayList};
use luz_control::protocol::types::probe::{ProbeParams, ProbeReport, ProbeResult};
use luz_control::protocol::types::vm::ShutdownParams;
use luz_control::server::MethodTable;

use crate::device::{Device, SHUTDOWN_TIMEOUT_MS};
use crate::saved;

/// The host probes (`luz-probe`), supplied by the binary: hypervisor backends stay out of this crate.
pub type Probe = Arc<dyn Fn() -> Vec<ProbeResult> + Send + Sync>;

/// Adds the device's methods to `table`.
pub fn add(table: &mut MethodTable, device: &Arc<Device>, probe: Option<Probe>) {
    let status = device.clone();
    table.add_plain("vm.status", move || Ok::<_, ErrorObject>(status.status()));
    let shutdown = device.clone();
    table.add_params("vm.shutdown", move |params: ShutdownParams| {
        shutdown.shutdown(params.timeout_ms.unwrap_or(SHUTDOWN_TIMEOUT_MS));
        Ok::<_, ErrorObject>(Empty {})
    });
    let kill = device.clone();
    table.add_plain("vm.kill", move || {
        kill.kill();
        Ok::<_, ErrorObject>(Empty {})
    });
    let display = device.clone();
    table.add_plain("display.info", move || {
        let displays = vec![display.display()];
        Ok::<_, ErrorObject>(DisplayList { displays })
    });
    let configure = device.clone();
    table.add_params("display.configure", move |params: DisplayConfig| {
        configure.configure_display(&params)
    });
    let frames = device.clone();
    table.add_params("display.frames", move |params: DisplaySelector| {
        frames.frames(params.index)
    });
    saved::handlers::add(table, device);
    if let Some(probe) = probe {
        table.add_params("probe", move |params: ProbeParams| {
            Ok::<_, ErrorObject>(run_probe(&probe, &params))
        });
    }
}

fn run_probe(probe: &Probe, params: &ProbeParams) -> ProbeReport {
    let results = probe()
        .into_iter()
        .filter(|result| params.checks.is_empty() || params.checks.contains(&result.name))
        .collect();
    ProbeReport { results }
}
