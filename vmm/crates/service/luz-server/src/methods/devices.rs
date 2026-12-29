// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `devices.*`: change, start, stop and delete devices and check their configuration (`docs/api.md`, "Devices");
//! new devices: `create.rs`.

use std::time::Duration;

use luz_api::protocol::{ErrorKind, Event};
use luz_api::types::common::DeviceAction;
use luz_api::types::devices::{
    DeviceInfo, DeviceList, DeviceRemoved, LaunchParams, Restart, StopParams, UpdateParams,
};
use luz_config::config::DeviceConfig;
use luz_library::images;
use luz_library::records::DeviceRecord;
use luz_library::rules::{check_labels, check_name};
use luz_runner::runtime::Launch;
use luz_runner::spec::unsupported_member;
use luz_runner::supervisor::RunError;

use super::{Context, display, google, memory, proxies, wishes};
use crate::limits;
use crate::service::{Failure, fail};
use crate::with_client;

const STOP_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) fn list(ctx: &Context) -> DeviceList {
    let devices = ctx.records();
    DeviceList {
        devices: devices.iter().map(|r| ctx.service.info(r)).collect(),
    }
}

pub(super) fn get(ctx: &Context, device: &str) -> Result<DeviceInfo, Failure> {
    let record = ctx.resolve(device)?;
    Ok(ctx.service.info(&record))
}

pub(super) fn update(ctx: &Context, params: UpdateParams) -> Result<DeviceInfo, Failure> {
    let service = ctx.service;
    let mut record = ctx.resolve(&params.device.0)?;
    ctx.check_owner(&record, params.force, "devices.update")?;
    if let Some(name) = params.name {
        check_free_name(ctx, &name.0, Some(&record.id))?;
        record.name = name.0;
    }
    if let Some(labels) = params.labels {
        check_labels(&labels).map_err(|e| fail(ErrorKind::InvalidParams, e))?;
        record.labels = labels;
    }
    let (mut told, mut hold) = (None, None);
    if let Some(mut config) = params.config {
        // Not while it starts with the kept one.
        hold = Some(service.holds.take(&record.id)?);
        let stopped = service.supervisor.live(&record.id).is_stopped();
        if !stopped && !proxies::alone_differs(&record.config, &config) {
            let message =
                "a new config needs the device stopped: only its proxy changes while it runs";
            return Err(fail(ErrorKind::VmState, message));
        }
        check_config(ctx, &config)?;
        google::services_resources(ctx, &mut config);
        told = proxies::switch(ctx, &record, &config)?;
        record.config = config;
    }
    if let Err(failure) = service.put(record.clone()) {
        if let Some(told) = told {
            told.take_back(ctx);
        }
        return Err(failure);
    }
    drop(hold);
    let info = service.info(&record);
    service.hub.broadcast(Event::DeviceUpdated(info.clone()));
    Ok(info)
}

pub(super) fn delete(ctx: &Context, params: DeviceAction) -> Result<(), Failure> {
    let service = ctx.service;
    let record = ctx.resolve(&params.device.0)?;
    ctx.check_owner(&record, params.force, "devices.delete")?;
    if !service.supervisor.live(&record.id).is_stopped() {
        service
            .supervisor
            .stop(&record.id, ctx.client, STOP_TIMEOUT)
            .map_err(run_failure)?;
    }
    let _hold = service.holds.take(&record.id)?;
    service.remove(&record.id)?;
    service.hub.broadcast(Event::DeviceRemoved(DeviceRemoved {
        device: record.id,
        by: ctx.client.into(),
    }));
    Ok(())
}

pub(super) fn start(ctx: &Context, params: &LaunchParams) -> Result<DeviceInfo, Failure> {
    let service = ctx.service;
    let record = ctx.resolve(&params.device.0)?;
    // What a cold start drops is as much as a kill.
    if params.cold && ctx.limited().is_some() && service.info(&record).suspended {
        ctx.check_owner(&record, false, "devices.start")?;
    }
    service.restarts.cancel(&record.id);
    launch(ctx, &record, None, params.cold)?;
    let starter = ctx.remote.map(|remote| remote.token);
    service.starters.started(&record.id, starter);
    let with = params.stop_with_client.then_some(ctx.client);
    service.with_client.started(&record.id, with);
    // The client may have gone while its device was being started.
    with_client::client_gone(service, ctx.client);
    Ok(service.info(&record))
}

/// Starts `record` for `ctx.client`; with `restart` the service starts it on its own (ADR 0021); `cold`: a suspended
/// device boots (ADR 0040).
pub(super) fn launch(
    ctx: &Context,
    record: &DeviceRecord,
    restart: Option<Restart>,
    cold: bool,
) -> Result<(), Failure> {
    let service = ctx.service;
    let _hold = service.holds.take(&record.id)?;
    // As it is now that nobody changes it: it may have got a proxy since it was looked up.
    let record = &service.resolve(&record.id)?;
    let image = check_config(ctx, &record.config)?;
    // A device that runs already is refused for that.
    if service.supervisor.live(&record.id).is_stopped() {
        memory::check(&record.config)?;
    }
    let mut proxy = proxies::for_start(ctx, &record.config)?;
    let layers = record
        .config
        .layers
        .iter()
        .filter_map(|id| luz_library::layers::find(&service.dirs.layers(), id))
        .map(|layer| layer.image())
        .collect();
    let launch = Launch {
        record,
        image: &image,
        device_dir: service.dirs.device(&record.id),
        layers,
        cold,
        proxy: proxy.address.take(),
        exit: proxy.exit.take(),
    };
    service
        .supervisor
        .start(&launch, ctx.client, restart)
        .map_err(run_failure)?;
    // Too many at once is said, not refused (ADR 0046).
    if let Some(notice) = limits::notice(service) {
        service.supervisor.note(&record.id, notice);
        let info = service.info(record);
        service.hub.broadcast(Event::DeviceUpdated(info));
    }
    Ok(())
}

pub(super) fn stop(ctx: &Context, params: StopParams) -> Result<DeviceInfo, Failure> {
    let service = ctx.service;
    let record = ctx.resolve(&params.device.0)?;
    ctx.check_owner(&record, params.force, "devices.stop")?;
    service.restarts.cancel(&record.id);
    let timeout = params
        .timeout_ms
        .map_or(STOP_TIMEOUT, |ms| Duration::from_millis(ms.into()));
    service
        .supervisor
        .stop(&record.id, ctx.client, timeout)
        .map_err(run_failure)?;
    Ok(service.info(&record))
}

pub(super) fn kill(ctx: &Context, params: DeviceAction) -> Result<DeviceInfo, Failure> {
    let service = ctx.service;
    let record = ctx.resolve(&params.device.0)?;
    ctx.check_owner(&record, params.force, "devices.kill")?;
    service.restarts.cancel(&record.id);
    service
        .supervisor
        .kill(&record.id, ctx.client)
        .map_err(run_failure)?;
    Ok(service.info(&record))
}

pub(super) fn check_free_name(
    ctx: &Context,
    name: &str,
    except: Option<&str>,
) -> Result<(), Failure> {
    check_name(name).map_err(|e| fail(ErrorKind::InvalidParams, e).with_detail("name"))?;
    if ctx.service.name_taken(name, except) {
        return Err(fail(ErrorKind::Conflict, "the name is taken").with_detail("name"));
    }
    Ok(())
}

/// The configuration's version, image and members this runtime can serve; returns the image.
pub(super) fn check_config(ctx: &Context, config: &DeviceConfig) -> Result<images::Image, Failure> {
    if !matches!(
        config.luz_config.as_str(),
        "1.0" | "1.1" | "1.2" | "1.3" | "1.4"
    ) {
        return Err(
            fail(ErrorKind::Incompatible, "luz-config 1.0 to 1.4").with_detail("config.luz_config")
        );
    }
    let pack = ctx.service.settings.crosvm();
    if let Some(member) = pack.and_then(|crosvm| unsupported_member(config, &crosvm)) {
        let missing = "not available with this runtime yet";
        return Err(fail(ErrorKind::NotSupported, missing).with_detail(member));
    }
    let selector = match &config.image.version {
        Some(version) => format!("{}@{version}", config.image.id),
        None => config.image.id.clone(),
    };
    let image = images::find(&ctx.service.settings.images_dir, &selector).ok_or_else(|| {
        fail(ErrorKind::NotFound, format!("no image `{selector}`")).with_detail("config.image")
    })?;
    wishes::check(ctx, config, &image)?;
    display::check(config)?;
    proxies::check_named(ctx, config)?;
    Ok(image)
}

pub(super) fn run_failure(error: RunError) -> Failure {
    match error {
        RunError::State(message) => fail(ErrorKind::VmState, message),
        RunError::Launch(message) => fail(ErrorKind::NotSupported, message),
    }
}
