// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `layers.*` (lea/1 1.1, ADR 0012): the user's layers, built by the service from a package of system apps.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use luz_api::protocol::{ErrorKind, Event};
use luz_api::types::common::Arch;
use luz_api::types::layers::{
    AddParams, AddProgress, LayerInfo, LayerKind, LayerList, LayerRemoved, LayerSource,
};
use luz_api::types::recipes::{LayerRecipe, SetupPart};
use luz_library::layers;

use super::Context;
use crate::service::{Failure, fail};

pub(super) const PROGRESS_EVERY: Duration = Duration::from_millis(500);
/// Only one layer is built at a time: a build unpacks hundreds of megabytes.
pub(super) static BUILDING: Mutex<()> = Mutex::new(());

/// Names of the devices that use the layer `id`.
pub(super) fn users(ctx: &Context, id: &str) -> Vec<String> {
    ctx.service
        .records()
        .into_iter()
        .filter(|record| record.config.layers.iter().any(|layer| layer == id))
        .map(|record| record.name)
        .collect()
}

pub(super) fn list(ctx: &Context) -> LayerList {
    let layers = layers::scan(&ctx.service.dirs.layers())
        .into_iter()
        .map(|layer| {
            let mut info = layer.info;
            info.devices = users(ctx, &info.id.0).len() as u32;
            info
        })
        .collect();
    LayerList { layers }
}

pub(super) fn host_arch() -> Arch {
    if cfg!(target_arch = "aarch64") {
        Arch::Arm64
    } else {
        Arch::X86_64
    }
}

/// `product/app/Calendar` as the device names it.
pub(super) fn removed(folders: &[String]) -> Vec<String> {
    folders.iter().map(|folder| format!("/{folder}")).collect()
}

/// The parts a device applies by itself, from their names in `luz-layers`.
pub(super) fn setup(parts: &[String]) -> Vec<SetupPart> {
    let part = |name: &String| match name.as_str() {
        "properties" => SetupPart::Properties,
        "settings" => SetupPart::Settings,
        "scripts" => SetupPart::Scripts,
        _ => SetupPart::Apps,
    };
    parts.iter().map(part).collect()
}

pub(super) fn info_of(
    built: luz_layers::Built,
    id: luz_api::types::layers::LayerId,
    name: String,
) -> LayerInfo {
    LayerInfo {
        id,
        name,
        kind: if built.google_services {
            LayerKind::GoogleServices
        } else {
            LayerKind::Files
        },
        arch: match built.arch.as_deref() {
            Some("arm64" | "arm64-v8a") => Arch::Arm64,
            Some(_) => Arch::X86_64,
            None => host_arch(),
        },
        api_level: built.api_level,
        partitions: built.partitions,
        packages: built.packages,
        added_permissions: built.added_permissions,
        source: LayerSource {
            name: built.source_name,
            sha256: built.source_sha256,
        },
        size_bytes: built.size_bytes,
        devices: 0,
        added_at_ms: built.added_at_ms,
        recipe: built.recipe.map(|recipe| LayerRecipe {
            image: recipe.image,
            removed: removed(&recipe.removed),
            setup: setup(&recipe.setup),
        }),
    }
}

/// Builds a layer from the package at `params.path`; progress goes to the clients as `layer.add_progress`.
pub(super) fn add(ctx: &Context, params: AddParams) -> Result<LayerInfo, Failure> {
    let source = Path::new(&params.path);
    if !source.is_absolute() || !source.exists() {
        return Err(
            fail(ErrorKind::InvalidParams, "no package at this absolute path").with_detail("path"),
        );
    }
    let _building = BUILDING
        .lock()
        .map_err(|_| fail(ErrorKind::InternalError, "a layer build failed"))?;
    let root = ctx.service.dirs.layers();
    std::fs::create_dir_all(&root).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = params.name.clone().unwrap_or(stem);
    let id = layers::free_id(&root, &name);
    let dir = root.join(&id.0);
    let hub = ctx.service.hub.clone();
    let mut last = Instant::now() - PROGRESS_EVERY;
    let mut progress = |stage: &str, percent: u8| {
        if last.elapsed() >= PROGRESS_EVERY || percent == 100 {
            last = Instant::now();
            hub.broadcast(Event::LayerAddProgress(AddProgress {
                path: params.path.clone(),
                stage: stage.into(),
                percent,
            }));
        }
    };
    let built = luz_layers::build(source, &dir, &mut progress).map_err(|e| {
        let _ = std::fs::remove_dir_all(&dir);
        fail(
            ErrorKind::InvalidParams,
            "the package cannot be made a layer",
        )
        .with_detail(e)
    })?;
    let info = info_of(built, id, name);
    layers::store(&root, &info).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
    ctx.service.hub.broadcast(Event::LayerAdded(info.clone()));
    Ok(info)
}

pub(super) fn delete(ctx: &Context, id: &str) -> Result<(), Failure> {
    let layer = layers::find(&ctx.service.dirs.layers(), id)
        .ok_or_else(|| fail(ErrorKind::NotFound, format!("no layer `{id}`")))?;
    let users = users(ctx, id);
    if !users.is_empty() {
        return Err(
            fail(ErrorKind::Conflict, "devices use the layer").with_detail(users.join(", "))
        );
    }
    std::fs::remove_dir_all(&layer.path).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
    ctx.service.hub.broadcast(Event::LayerRemoved(LayerRemoved {
        id: layer.info.id,
        by: ctx.client.into(),
    }));
    Ok(())
}
