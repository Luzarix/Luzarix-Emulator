// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `service.*`, `images.*` and `device.*` (`docs/api.md`, "Methods").

use std::time::Duration;

use luz_api::protocol::{API_VERSIONS, ErrorKind, ErrorObject, Event};
use luz_api::types::common::Arch;
use luz_api::types::device::{CallParams, EndpointInfo, SubscribeParams};
use luz_api::types::images::{ImageInfo, ImageList, ImageRemoved};
use luz_api::types::session::{DeviceCounts, HostInfo, HostOs, ServiceInfo, ShutdownParams};
use luz_library::{images, prepared};
use luz_runner::lvmp::CallError;
use serde_json::Value;

use super::Context;
use crate::service::{Failure, fail};

const CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// `app.install` and `file.put` of a device: gigabytes to send, then Android compiles the app.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// `agent.trace` of a device: a minute of recording, then up to 64 MiB out of the device.
pub(super) const TRACE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const SHUTDOWN_STOP: Duration = Duration::from_secs(20);
pub(crate) const SERVER: &str = concat!("luzd/", env!("CARGO_PKG_VERSION"));

pub(super) fn service_info(ctx: &Context) -> ServiceInfo {
    let service = ctx.service;
    let runtime = service.supervisor.runtime();
    let problems = runtime.problems();
    let mut running = service.supervisor.running();
    running.retain(|device| ctx.sees(device));
    ServiceInfo {
        server: SERVER.into(),
        versions: API_VERSIONS.iter().map(|v| (*v).into()).collect(),
        host: HostInfo {
            os: if cfg!(windows) {
                HostOs::Windows
            } else {
                HostOs::Macos
            },
            arch: if cfg!(target_arch = "aarch64") {
                Arch::Arm64
            } else {
                Arch::X86_64
            },
            hypervisor_ready: problems.is_empty(),
        },
        data_dir: service.dirs.data.to_string_lossy().into_owned(),
        images_dir: service.settings.images_dir.to_string_lossy().into_owned(),
        devices: DeviceCounts {
            total: ctx.records().len() as u32,
            running: running.len() as u32,
        },
        clients: service.hub.count() as u32,
        started_at_ms: service.started_at_ms,
        runtime: runtime.name().into(),
        problems,
    }
}

pub(super) fn service_shutdown(ctx: &Context, params: &ShutdownParams) -> Result<(), Failure> {
    let (supervisor, prepares) = (&ctx.service.supervisor, &ctx.service.prepares);
    let running = supervisor.running();
    if !running.is_empty() && !params.stop_devices {
        return Err(
            fail(ErrorKind::Busy, "devices run").with_detail(format!("{} devices", running.len()))
        );
    }
    if prepares.any() && !params.stop_devices {
        return Err(fail(ErrorKind::Busy, "an image is being prepared"));
    }
    prepares.end(SHUTDOWN_STOP);
    ctx.service.builds.end(SHUTDOWN_STOP);
    for id in running {
        let _ = supervisor.stop(&id, ctx.client, SHUTDOWN_STOP);
    }
    ctx.service.request_shutdown();
    Ok(())
}

/// Every installed image with the number of devices that boot it.
pub(super) fn images_list(ctx: &Context) -> ImageList {
    let records = ctx.service.records();
    let prepared_dir = ctx.service.dirs.prepared();
    let images = images::scan(&ctx.service.settings.images_dir)
        .into_iter()
        .map(|image| {
            let prepared = prepared::find(&prepared_dir, &image).map(|disk| disk.record.info());
            let mut info = image.info;
            info.prepared = prepared;
            info.devices = records
                .iter()
                .filter(|r| r.config.image.id == info.id)
                .count() as u32;
            info
        })
        .collect();
    ImageList { images }
}

pub(super) fn images_info(ctx: &Context, selector: &str) -> Result<ImageInfo, Failure> {
    images_list(ctx)
        .images
        .into_iter()
        .find(|info| selector == info.id || selector == format!("{}@{}", info.id, info.version))
        .ok_or_else(|| fail(ErrorKind::NotFound, format!("no image `{selector}`")))
}

pub(super) fn images_delete(ctx: &Context, selector: &str) -> Result<(), Failure> {
    let info = images_info(ctx, selector)?;
    ctx.service.prepares.check_free(&info.id)?;
    ctx.service.imports.check_free(&info.id)?;
    if info.devices > 0 {
        return Err(fail(ErrorKind::Conflict, "devices use the image")
            .with_detail(format!("{} devices", info.devices)));
    }
    let images_dir = &ctx.service.settings.images_dir;
    let on_it = images::made_of(images_dir, &info.id);
    if !on_it.is_empty() {
        return Err(
            fail(ErrorKind::Conflict, "other images are made of it").with_detail(on_it.join(", "))
        );
    }
    let image = images::find(images_dir, selector)
        .ok_or_else(|| fail(ErrorKind::NotFound, format!("no image `{selector}`")))?;
    std::fs::remove_dir_all(&image.path).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
    forget_prepared(ctx, &info.id);
    ctx.service.hub.broadcast(Event::ImageRemoved(ImageRemoved {
        id: info.id,
        version: info.version,
        by: ctx.client.into(),
    }));
    Ok(())
}

/// Deletes the prepared disk of an image that went away or was replaced (ADR 0029).
pub(super) fn forget_prepared(ctx: &Context, image: &str) {
    let _writing = ctx.service.prepares.writing();
    // What cannot be deleted now goes at the service's next start.
    let _ = prepared::remove(&ctx.service.dirs.prepared(), image);
}

/// One LVMP method of a running device; LVMP errors come back unchanged.
pub(super) fn device_call(ctx: &Context, params: CallParams) -> Result<Value, Failure> {
    if params.method == "session.hello" {
        return Err(fail(
            ErrorKind::InvalidParams,
            "session.hello is the service's own",
        )
        .with_detail("method"));
    }
    let record = ctx.resolve(&params.device.0)?;
    let timeout = match params.method.as_str() {
        "app.install" | "file.put" => TRANSFER_TIMEOUT,
        "agent.trace" => TRACE_TIMEOUT,
        _ => CALL_TIMEOUT,
    };
    let result = ctx.service.supervisor.call(
        &record.id,
        &params.method,
        params.params,
        ctx.request_id,
        timeout,
    );
    result.map_err(lvmp_failure)
}

/// The failure of an LVMP call: the device's own error unchanged, or what kept the call from it.
pub(super) fn lvmp_failure(error: CallError) -> Failure {
    if let Some(object) = error
        .error
        .and_then(|e| serde_json::from_value::<ErrorObject>(e).ok())
    {
        return object;
    }
    match error.kind.as_str() {
        "vm_state" => fail(ErrorKind::VmState, error.message),
        "timeout" => fail(ErrorKind::Timeout, error.message),
        _ => fail(ErrorKind::VmState, error.message)
            .with_detail("the device's control channel ended"),
    }
}

pub(super) fn device_subscribe(ctx: &Context, params: &SubscribeParams) -> Result<(), Failure> {
    let record = ctx.resolve(&params.device.0)?;
    ctx.service
        .hub
        .subscribe(ctx.client_id, &record.id, &params.events);
    Ok(())
}

pub(super) fn device_endpoint(ctx: &Context, device: &str) -> Result<EndpointInfo, Failure> {
    let record = ctx.resolve(device)?;
    let supervisor = &ctx.service.supervisor;
    let versions = supervisor
        .lvmp_versions(&record.id)
        .ok_or_else(|| fail(ErrorKind::VmState, "the device is not running"))?;
    Ok(EndpointInfo {
        lvmp: supervisor.runtime().endpoint(&record.id),
        lvmp_versions: versions,
    })
}
