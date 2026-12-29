// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Functional probes for the readiness check: the verdict on virtualization comes from
//! running a vCPU, not from firmware flags. Results use the LVMP `probe` result type.

#![forbid(unsafe_code)]

use luz_control::protocol::types::probe::ProbeResult;

#[cfg(windows)]
mod whp;

/// Port-write exits the hypervisor probe runs to measure the exit cost.
pub const EXIT_SAMPLES: u16 = 20_000;

/// Why this computer cannot run devices, found out at once and without running anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Obstacle {
    /// The id of a problem of `service.info` (`docs/api.md`, "Readiness").
    pub id: &'static str,
    /// For people.
    pub message: &'static str,
}

/// `None`: the hypervisor of this computer runs.
pub fn obstacle() -> Option<Obstacle> {
    #[cfg(windows)]
    {
        luz_hypervisor_whp::obstacle().map(whp::describe)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Runs every probe of this OS, in order.
pub fn run_all() -> Vec<ProbeResult> {
    #[cfg(windows)]
    {
        whp::run_all()
    }
    #[cfg(not(windows))]
    {
        vec![ProbeResult {
            name: "hypervisor.functional".into(),
            ok: false,
            detail: "the Hypervisor.framework probe comes with stage A7".into(),
            duration_ms: 0,
        }]
    }
}
