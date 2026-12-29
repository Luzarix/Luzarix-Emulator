// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! New devices: `devices.create`, from the plain image or from its prepared disk (ADR 0029), and `devices.clone`.

use std::sync::PoisonError;

use luz_api::protocol::{ErrorKind, Event};
use luz_api::types::devices::{CloneParams, CreateParams, DeviceInfo};
use luz_config::config::DeviceConfig;
use luz_library::ids::{now_ms, random_below, random_device_id};
use luz_library::images::{self, Image};
use luz_library::prepared;
use luz_library::records::{self, DeviceRecord};
use luz_library::rules::{check_labels, free_adb_port};
use luz_runner::spec::userdata_mib;

use super::Context;
use super::devices::{check_config, check_free_name};
use super::google;
use crate::limits::{self, Computer};
use crate::service::{Failure, fail};

pub(super) fn create(ctx: &Context, params: CreateParams) -> Result<DeviceInfo, Failure> {
    check_free_name(ctx, &params.name.0, None)?;
    check_labels(&params.labels).map_err(|e| fail(ErrorKind::InvalidParams, e))?;
    let mut config = params.config;
    let image = check_config(ctx, &config)?;
    google::services_resources(ctx, &mut config);
    // After Google's: what a device needs comes before what the computer has to spare.
    if let Some(computer) = Computer::read(&ctx.service.dirs.data, None) {
        limits::size_left_out(&mut config, &computer);
    }
    let calm = &image.calm_wallpapers;
    if config.wallpaper.is_none() && !calm.is_empty() {
        config.wallpaper = Some(calm[random_below(calm.len())].clone());
    }
    let id = device_id()?;
    let prepared = params.prepared.unwrap_or(true) && from_prepared(ctx, &image, &config, &id);
    let record = DeviceRecord {
        id,
        name: params.name.0,
        labels: params.labels,
        creator: ctx.client.into(),
        created_at_ms: now_ms(),
        config,
        adb_port: 0,
        prepared,
    };
    add(ctx, record)
}

/// A copy of a disk gets its own identity from the agent and what starts it; without them all copies would be one
/// device to every app (ADR 0047).
pub(super) fn check_identity(image: &Image) -> Result<(), Failure> {
    if images::has_agent(&image.info) {
        return Ok(());
    }
    let message = format!(
        "image `{}` cannot give a copied device an identity of its own: it has no Luzarix agent",
        image.info.id
    );
    Err(fail(ErrorKind::NotSupported, message).with_detail("no_agent"))
}

pub(super) fn clone(ctx: &Context, params: CloneParams) -> Result<DeviceInfo, Failure> {
    let service = ctx.service;
    let source = ctx.resolve(&params.device.0)?;
    if !service.supervisor.live(&source.id).is_stopped() {
        return Err(fail(
            ErrorKind::VmState,
            "the source device must be stopped",
        ));
    }
    if let Some(image) = images::find(&service.settings.images_dir, &source.config.image.id) {
        check_identity(&image)?;
    }
    // Half of its Android is in the saved state, and that cannot go with the copy (ADR 0040).
    if service.is_suspended(&source.id) {
        let message = "the source device is suspended: start it and stop it first";
        return Err(fail(ErrorKind::VmState, message));
    }
    let _hold = service.holds.take(&source.id)?;
    check_free_name(ctx, &params.name.0, None)?;
    check_labels(&params.labels).map_err(|e| fail(ErrorKind::InvalidParams, e))?;
    let record = DeviceRecord {
        id: device_id()?,
        name: params.name.0,
        labels: params.labels,
        creator: ctx.client.into(),
        created_at_ms: now_ms(),
        config: source.config.clone(),
        adb_port: 0,
        prepared: false,
    };
    let (from, to) = (
        service.dirs.device(&source.id),
        service.dirs.device(&record.id),
    );
    if let Err(error) = service.supervisor.runtime().clone_disks(&from, &to) {
        let _ = std::fs::remove_dir_all(&to);
        return Err(fail(
            ErrorKind::Resource,
            format!("the copy failed: {error}"),
        ));
    }
    add(ctx, record)
}

fn device_id() -> Result<String, Failure> {
    random_device_id().map_err(|e| fail(ErrorKind::Resource, e.to_string()))
}

/// Copies the image's prepared disk into the folder of the new device `id`; the copy gets its own identity at its
/// first start, like a clone. `false`: there is no such disk, it does not fit the configuration or the copy failed —
/// the device then starts from the plain image.
fn from_prepared(ctx: &Context, image: &Image, config: &DeviceConfig, id: &str) -> bool {
    let service = ctx.service;
    let dir = service.dirs.prepared();
    let _reading = service.prepares.reading();
    let Some(found) = prepared::find(&dir, image) else {
        return false;
    };
    if !found.fits(config, userdata_mib(config)) {
        return false;
    }
    // Next to the prepared disk first: an unfinished copy is never taken for a device.
    let work = prepared::work_folder(&dir, "copy", id);
    let runtime = service.supervisor.runtime();
    let copied = runtime.clone_disks(&found.folder, &work).is_ok()
        && prepared::place(&work, &service.dirs.device(id)).is_ok();
    if !copied {
        let _ = prepared::remove_work(&work);
    }
    copied
}

/// Writes the record of a new device whose folder may already hold its disk. Copying takes a while, so its name is
/// checked again and its ADB port chosen here, one new device at a time.
fn add(ctx: &Context, mut record: DeviceRecord) -> Result<DeviceInfo, Failure> {
    let service = ctx.service;
    let added = {
        let _one = service
            .adding
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        check_free_name(ctx, &record.name, None)
            .and_then(|()| adb_port(ctx))
            .and_then(|port| {
                record.adb_port = port;
                service.put(record.clone())
            })
    };
    if let Err(failure) = added {
        let _ = records::remove(&service.dirs, &record.id);
        return Err(failure);
    }
    let info = service.info(&record);
    service.hub.broadcast(Event::DeviceAdded(info.clone()));
    Ok(info)
}

fn adb_port(ctx: &Context) -> Result<u16, Failure> {
    let mut held = ctx.service.prepares.adb_ports();
    held.extend(ctx.service.records().iter().map(|r| r.adb_port));
    free_adb_port(&held).ok_or_else(|| fail(ErrorKind::Resource, "no free ADB port in 7100–7299"))
}
