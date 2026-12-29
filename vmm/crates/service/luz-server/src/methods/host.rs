// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `host.check` (1.4, ADR 0018): the hypervisor probes of this process, the runtime's GPU check and the video encoders (1.9,
//! ADR 0048), kept until `refresh` or the service's restart. On Windows the Visual C++ runtime row comes with them (ADR 0026).

use luz_api::types::host::{CheckParams, CheckRow, CheckStatus, GpuTier, HostCheck, HostGpu};
use luz_library::ids::now_ms;

use super::Context;
use crate::limits::{self, Computer};
use crate::stream_codec;

#[cfg(windows)]
mod vc_runtime;

const UPDATE_DRIVER: &str = "Update the graphics driver, then run the check again.";

pub(super) fn check(ctx: &Context, params: &CheckParams) -> HostCheck {
    let service = ctx.service;
    let kept = service.host_check.lock().ok().and_then(|kept| kept.clone());
    let speed = kept.and_then(|kept| kept.limits?.disk_write_mib_s);
    let mut result = checked(ctx, params);
    let data = &service.dirs.data;
    // The disk is measured only on request: it writes.
    let speed = if params.refresh {
        limits::disk_speed(data)
    } else {
        speed
    };
    // The free space changes: the limits are calculated on every call.
    result.limits = Computer::read(data, Some(&result.gpu)).map(|computer| computer.limits(speed));
    if let Ok(mut kept) = service.host_check.lock() {
        *kept = Some(result.clone());
    }
    result
}

/// The checks themselves, from the last run unless `refresh` asks for a new one.
fn checked(ctx: &Context, params: &CheckParams) -> HostCheck {
    let service = ctx.service;
    if !params.refresh
        && let Some(kept) = service.host_check.lock().ok().and_then(|kept| kept.clone())
        && !outdated(ctx, &kept)
    {
        return kept;
    }
    let mut checks: Vec<CheckRow> = luz_probe::run_all()
        .into_iter()
        .map(|probe| CheckRow {
            id: probe.name,
            status: if probe.ok {
                CheckStatus::Ok
            } else {
                CheckStatus::Blocker
            },
            message: probe.detail,
            hint: None,
        })
        .collect();
    #[cfg(windows)]
    checks.push(vc_runtime::row());
    let gpu = match service.supervisor.runtime().graphics_check(params.refresh) {
        Ok(gpu) => {
            checks.push(gpu_row(&gpu));
            gpu
        }
        Err(error) => {
            checks.push(CheckRow {
                id: "gpu.vulkan".into(),
                status: CheckStatus::Unknown,
                message: format!("the GPU check could not run: {error}"),
                hint: None,
            });
            HostGpu {
                tier: GpuTier::Software,
                reason: error,
                gpus: Vec::new(),
                chosen: None,
                probe: None,
                memory: None,
            }
        }
    };
    let encoders = stream_codec::encoders(&gpu, params.refresh);
    HostCheck {
        checked_at_ms: now_ms(),
        checks,
        gpu,
        encoders,
        limits: None,
    }
}

/// A kept result that says the GPU renders while a device fell back since (its start failed on the GPU and the
/// runtime recorded it): the GPU part is read again.
fn outdated(ctx: &Context, kept: &HostCheck) -> bool {
    let supervisor = &ctx.service.supervisor;
    kept.gpu.tier == GpuTier::Vulkan
        && supervisor.running().iter().any(|id| {
            supervisor
                .live(id)
                .graphics
                .is_some_and(|graphics| graphics.fallback.is_some())
        })
}

/// The `gpu.vulkan` row: which GPU renders, or why devices draw on the processor.
fn gpu_row(gpu: &HostGpu) -> CheckRow {
    let chosen = gpu.chosen.and_then(|index| gpu.gpus.get(index as usize));
    let (status, message, hint) = match (gpu.tier, chosen) {
        (GpuTier::Vulkan, Some(device)) => (
            CheckStatus::Ok,
            format!(
                "{} renders the devices (driver {}, Vulkan {})",
                device.name, device.driver, device.vulkan
            ),
            None,
        ),
        (GpuTier::Compat, _) => (
            CheckStatus::Warning,
            format!("devices draw on the processor: {}", gpu.reason),
            Some(UPDATE_DRIVER.into()),
        ),
        _ => (
            CheckStatus::Warning,
            format!("devices draw on the processor: {}", gpu.reason),
            None,
        ),
    };
    CheckRow {
        id: "gpu.vulkan".into(),
        status,
        message,
        hint,
    }
}
