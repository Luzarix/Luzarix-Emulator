// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The graphics mode of one device (ADR 0018), resolved before the VM starts: its own choice, or what `auto`
//! becomes on this host. An explicit `gpu` never falls back: the start fails with the reason.

use std::fmt;
use std::path::PathBuf;

use serde::Serialize;

use crate::child::SELECT_GPU;
use crate::gpu::Gpu;
use crate::host::Host;
use crate::probe;
use crate::survey::{NO_BACKEND, Tier, survey};

/// A device's graphics setting, and the mode it resolves to (never `auto` then).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Auto,
    Gpu,
    HostCpu,
    GuestCpu,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gpu => "gpu",
            Self::HostCpu => "host-cpu",
            Self::GuestCpu => "guest-cpu",
        }
    }

    pub fn from_name(name: &str) -> Option<Mode> {
        [Self::Auto, Self::Gpu, Self::HostCpu, Self::GuestCpu]
            .into_iter()
            .find(|mode| mode.name() == name)
    }
}

/// What the choice needs of a device.
#[derive(Debug, Clone)]
pub struct Device {
    pub requested: Mode,
    /// The gfxstream backend next to the device's crosvm.
    pub backend: PathBuf,
    /// The service's cache folder, or the device's own without one.
    pub cache: PathBuf,
}

/// `vm.status` `graphics` (LVMP 1.8) as its JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resolution {
    pub requested: Mode,
    pub mode: Mode,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<Gpu>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback: Option<String>,
}

/// The device's explicit mode cannot run on this host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicsError(pub String);

impl fmt::Display for GraphicsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GraphicsError {}

impl Resolution {
    fn plain(requested: Mode, mode: Mode, reason: &str) -> Resolution {
        Resolution {
            requested,
            mode,
            reason: reason.to_string(),
            gpu: None,
            fallback: None,
        }
    }

    /// The variable crosvm's process gets: gfxstream selects the GPU by the loader's index.
    pub fn environment(&self) -> Option<(&'static str, String)> {
        let gpu = self.gpu.as_ref().filter(|_| self.mode == Mode::Gpu)?;
        Some((SELECT_GPU, gpu.index.to_string()))
    }
}

pub fn resolve(host: &dyn Host, device: &Device) -> Result<Resolution, GraphicsError> {
    let requested = device.requested;
    if requested == Mode::GuestCpu {
        return Ok(Resolution::plain(requested, Mode::GuestCpu, "chosen"));
    }
    if !device.backend.exists() {
        if requested != Mode::Auto {
            let name = requested.name();
            return Err(GraphicsError(format!(
                "graphics `{name}` needs the runtime's gfxstream backend"
            )));
        }
        return Ok(Resolution::plain(requested, Mode::GuestCpu, NO_BACKEND));
    }
    if requested == Mode::HostCpu {
        return Ok(Resolution::plain(requested, Mode::HostCpu, "chosen"));
    }
    let found = survey(host, &device.backend, &device.cache, false);
    let target = found.target().cloned();
    if requested == Mode::Gpu {
        let Some(target) = target else {
            return Err(GraphicsError(format!("graphics `gpu`: {}", found.reason)));
        };
        if found.probe.as_ref().is_some_and(|probe| !probe.ok) {
            return Err(GraphicsError(format!(
                "graphics `gpu`: {}; choose Automatic or Processor",
                found.reason
            )));
        }
        let mut drawing = Resolution::plain(requested, Mode::Gpu, "chosen");
        drawing.gpu = Some(target);
        return Ok(drawing);
    }
    if found.tier == Tier::Vulkan {
        let mut drawing = Resolution::plain(requested, Mode::Gpu, &found.reason);
        drawing.gpu = target;
        return Ok(drawing);
    }
    let mut drawing = Resolution::plain(requested, Mode::GuestCpu, &found.reason);
    drawing.fallback = (found.tier == Tier::Compat).then_some(found.reason);
    Ok(drawing)
}

/// A GPU device of `auto` ended before Android booted: the next `auto` start of any device uses the processor
/// until the driver or the runtime changes.
pub fn record_failure(host: &dyn Host, device: &Device, drawing: &Resolution, reason: &str) {
    if drawing.requested == Mode::Auto
        && drawing.mode == Mode::Gpu
        && let Some(gpu) = &drawing.gpu
    {
        probe::record_failure(host, &device.backend, gpu, &device.cache, reason);
    }
}

/// The host GPU was lost under a GPU device (ADR 0021); returns the GPU's incidents in the last 30 minutes.
pub fn record_loss(host: &dyn Host, device: &Device, drawing: &Resolution) -> usize {
    match &drawing.gpu {
        Some(gpu) if drawing.mode == Mode::Gpu => {
            probe::record_loss(host, &device.backend, gpu, &device.cache)
        }
        _ => 0,
    }
}
