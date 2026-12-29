// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The graphics choice of a start (ADR 0018) behind a trait: `luz-graphics` (task R3) implements it with the host
//! GPUs, the functional check and the kept results; until then [`ProcessorOnly`] draws on the guest's processor.

use luz_control::protocol::types::graphics::{GraphicsChoice, GraphicsMode, VmGraphics};

use crate::spec::{DeviceSpec, Graphics};

/// How this start draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawing {
    /// `gpu`, `host-cpu` or `guest-cpu` (never `auto`).
    pub mode: Graphics,
    /// The Vulkan device gfxstream renders on (`gpu`).
    pub gpu_index: Option<u32>,
    /// What `vm.status` reports.
    pub status: VmGraphics,
}

/// The graphics policy of the runtime.
pub trait GraphicsPolicy: Send + Sync {
    /// The mode of this start; an error stops the start (`runtime.err` gets it).
    fn resolve(&self, spec: &DeviceSpec) -> Result<Drawing, String>;

    /// The host GPU was lost under the device (ADR 0021); returns the incidents in the policy's window.
    fn record_loss(&self, _spec: &DeviceSpec, _drawing: &Drawing) -> u32 {
        0
    }

    /// The GPU path failed to start: `auto` uses the processor from now on.
    fn record_failure(&self, _spec: &DeviceSpec, _drawing: &Drawing, _cause: &str) {}
}

/// Draws on the guest's processor: `auto` and `guest-cpu`; the host modes need `luz-graphics`.
pub struct ProcessorOnly;

pub fn choice(mode: Graphics) -> GraphicsChoice {
    match mode {
        Graphics::Auto => GraphicsChoice::Auto,
        Graphics::Gpu => GraphicsChoice::Gpu,
        Graphics::HostCpu => GraphicsChoice::HostCpu,
        Graphics::GuestCpu => GraphicsChoice::GuestCpu,
    }
}

impl GraphicsPolicy for ProcessorOnly {
    fn resolve(&self, spec: &DeviceSpec) -> Result<Drawing, String> {
        let reason = match spec.graphics {
            Graphics::GuestCpu => "chosen",
            Graphics::Auto => "this luzvm has no graphics check yet",
            Graphics::Gpu | Graphics::HostCpu => {
                return Err(format!(
                    "the graphics mode {} needs the graphics check, which this luzvm does not have yet",
                    spec.graphics.name()
                ));
            }
        };
        Ok(Drawing {
            mode: Graphics::GuestCpu,
            gpu_index: None,
            status: VmGraphics {
                requested: choice(spec.graphics),
                mode: GraphicsMode::GuestCpu,
                reason: reason.into(),
                gpu: None,
                fallback: None,
            },
        })
    }
}
