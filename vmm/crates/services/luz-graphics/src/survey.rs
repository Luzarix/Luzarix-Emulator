// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The host's answer for `auto`: every GPU (issues marked), the one picked and its check. Its JSON is `HostGpu`
//! of lea/1 1.4, what `graphics check` prints.

use std::path::Path;

use serde::Serialize;

use crate::gpu::{Gpu, Kind};
use crate::host::Host;
use crate::probe::{self, Probe};
use crate::rules::{self, known_issue};

pub const BACKEND: &str = "gfxstream_backend.dll";
/// Below this budget of video memory `auto` does not start on the GPU: a device holds ~100-180 MB.
const MIN_AVAILABLE_MB: u64 = 256;
/// Incidents in 30 minutes after which `auto` leaves the GPU (ADR 0021).
const LOSSES_FOR_FALLBACK: usize = 3;
pub(crate) const NO_BACKEND: &str = "the runtime has no gfxstream backend";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Vulkan,
    Compat,
    Software,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Memory {
    pub total_mb: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available_mb: Option<u64>,
}

/// `HostGpu`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Survey {
    pub tier: Tier,
    pub reason: String,
    pub gpus: Vec<Gpu>,
    /// Index in `gpus` of the device `auto` renders on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probe: Option<Probe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<Memory>,
}

impl Survey {
    fn software(gpus: Vec<Gpu>, reason: &str) -> Survey {
        Survey {
            tier: Tier::Software,
            reason: reason.to_string(),
            gpus,
            chosen: None,
            probe: None,
            memory: None,
        }
    }

    /// The device `auto` picked.
    pub fn target(&self) -> Option<&Gpu> {
        self.chosen.and_then(|at| self.gpus.get(at))
    }
}

/// The hardware GPU `auto` picks: DXGI's high-performance adapter, else gfxstream's own order (discrete first,
/// then the newest Vulkan; of equals the first). Its position in `gpus`.
pub fn choose(gpus: &[Gpu], preferred: Option<u64>) -> Option<usize> {
    let hardware = || gpus.iter().enumerate().filter(|(_, gpu)| gpu.is_hardware());
    let matched = preferred.and_then(|luid| hardware().find(|(_, gpu)| gpu.luid == Some(luid)));
    let best = || {
        hardware().reduce(|best, next| {
            let rank = |gpu: &Gpu| (gpu.kind == Kind::Discrete, gpu.api);
            if rank(next.1) > rank(best.1) {
                next
            } else {
                best
            }
        })
    };
    matched.or_else(best).map(|(at, _)| at)
}

/// Looks at the host for the runtime whose backend is `backend`; `folder` keeps the check's results.
pub fn survey(host: &dyn Host, backend: &Path, folder: &Path, refresh: bool) -> Survey {
    if !backend.exists() {
        return Survey::software(Vec::new(), NO_BACKEND);
    }
    let rules = rules::shipped();
    let mut gpus: Vec<Gpu> = (0u32..)
        .zip(host.devices())
        .map(|(index, device)| Gpu::from_device(index, &device))
        .collect();
    for gpu in &mut gpus {
        if gpu.is_hardware() {
            gpu.issue = known_issue(gpu, &rules);
        }
    }
    let Some(chosen) = choose(&gpus, host.preferred_luid()) else {
        return Survey::software(gpus, "no hardware GPU with Vulkan");
    };
    let mut found = Survey::software(gpus, "");
    found.chosen = Some(chosen);
    judge(host, backend, folder, refresh, &mut found, chosen);
    found
}

/// The tier of the picked device and the reason for it.
fn judge(
    host: &dyn Host,
    backend: &Path,
    folder: &Path,
    refresh: bool,
    found: &mut Survey,
    chosen: usize,
) {
    let target = found.gpus[chosen].clone();
    let name = &target.name;
    found.tier = Tier::Compat;
    if let Some(issue) = &target.issue {
        found.reason = format!("{name}: {issue}");
        return;
    }
    let result = probe::run(host, backend, &target, folder, refresh);
    let (ok, error) = (result.ok, result.error.clone());
    found.probe = Some(result);
    if !ok {
        let error = error.filter(|text| !text.is_empty());
        let error = error.unwrap_or_else(|| "gfxstream failed".to_string());
        found.reason = format!("{name}: {error}");
        return;
    }
    let losses = probe::recent_losses(host, backend, &target, folder);
    if losses >= LOSSES_FOR_FALLBACK {
        found.reason =
            format!("{name}: the graphics card was reset {losses} times in the last 30 minutes");
        return;
    }
    let budget = target.luid.and_then(|luid| host.video_memory(luid));
    found.memory = budget.map(|memory| Memory {
        total_mb: memory.total_mb,
        available_mb: memory.available_mb,
    });
    if let Some(available) = budget.and_then(|memory| memory.available_mb)
        && available < MIN_AVAILABLE_MB
    {
        found.reason = format!("{name}: only {available} MB of video memory available");
        return;
    }
    found.tier = Tier::Vulkan;
    found.reason = format!("{name} ({})", target.kind.name());
}
