// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a device with Google services gets when its configuration does not say.

use luz_api::types::layers::LayerKind;
use luz_config::config::{CpuConfig, DeviceConfig, MemoryConfig};

use super::Context;

const CPUS: u8 = 4;
const MEMORY_MIB: u32 = 4096;

/// A Google services layer gets 4 vCPU (within the profile's limit) and 4 GB when the config has no count; 2 / 2 is too few.
pub(super) fn services_resources(ctx: &Context, config: &mut DeviceConfig) {
    let layers = ctx.service.dirs.layers();
    let google = config.layers.iter().any(|id| {
        luz_library::layers::find(&layers, id)
            .is_some_and(|layer| layer.info.kind == LayerKind::GoogleServices)
    });
    if !google {
        return;
    }
    if config.cpu.as_ref().is_none_or(|cpu| cpu.count.is_none()) {
        let cpus = CPUS.min(config.profile.defaults().cpu_limit);
        config.cpu.get_or_insert_with(CpuConfig::default).count = Some(cpus);
    }
    if config
        .memory
        .as_ref()
        .is_none_or(|memory| memory.size_mib.is_none())
    {
        config
            .memory
            .get_or_insert_with(MemoryConfig::default)
            .size_mib = Some(MEMORY_MIB);
    }
}
