// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `devices.suspend` and `snapshots.*` (`docs/api.md`, "Snapshots", ADR 0040).

use luz_api::protocol::{Call, ErrorKind};
use luz_api::types::common::DeviceAction;
use luz_api::types::devices::DeviceInfo;
use luz_api::types::snapshots::{SnapshotInfo, SnapshotList, SnapshotParams};
use luz_library::records::DeviceRecord;
use luz_runner::lvmp::CallError;
use luz_runner::runtime::SnapshotAction;
use luz_snapshot::SnapshotError;
use serde_json::Value;

use super::{Context, devices, empty, json, other};
use crate::service::{Failure, fail};

/// Runs a call about saved states.
pub(super) fn dispatch(ctx: &Context, call: Call) -> Result<Value, Failure> {
    match call {
        Call::DevicesSuspend(params) => json(suspend(ctx, &params)?),
        Call::SnapshotsList(params) => {
            let record = ctx.resolve(&params.device.0)?;
            json(SnapshotList::of(&ctx.service.dirs.device(&record.id)))
        }
        Call::SnapshotsSave(params) => json(save(ctx, &params)?),
        Call::SnapshotsLoad(params) => json(load(ctx, &params)?),
        Call::SnapshotsDelete(params) => empty(delete(ctx, &params)),
        _ => Err(fail(
            ErrorKind::InternalError,
            "not a call about saved states",
        )),
    }
}

fn suspend(ctx: &Context, params: &DeviceAction) -> Result<DeviceInfo, Failure> {
    let service = ctx.service;
    let record = ctx.resolve(&params.device.0)?;
    ctx.check_owner(&record, params.force, "devices.suspend")?;
    service.restarts.cancel(&record.id);
    let suspended = service.supervisor.suspend(&record.id, ctx.client);
    suspended.map_err(from_runtime)?;
    Ok(service.info(&record))
}

fn save(ctx: &Context, params: &SnapshotParams) -> Result<SnapshotInfo, Failure> {
    let service = ctx.service;
    let record = owned(ctx, params, "snapshots.save")?;
    let _hold = service.holds.take(&record.id)?;
    if !service.supervisor.live(&record.id).is_stopped() {
        let saved = service.supervisor.save_snapshot(&record.id, &params.name);
        return serde_json::from_value(saved.map_err(from_runtime)?)
            .map_err(|error| fail(ErrorKind::InternalError, error.to_string()));
    }
    at_rest(ctx, SnapshotAction::Save, &record, &params.name)
}

/// The device ends when it runs, takes the snapshot in place of what it had, and runs again if it did: with what it
/// had when the snapshot could not be put back.
fn load(ctx: &Context, params: &SnapshotParams) -> Result<DeviceInfo, Failure> {
    let service = ctx.service;
    let record = owned(ctx, params, "snapshots.load")?;
    let hold = service.holds.take(&record.id)?;
    let folder = service.dirs.device(&record.id);
    // Before the device ends for it.
    luz_snapshot::find(&folder, &params.name).map_err(from_files)?;
    service.restarts.cancel(&record.id);
    let running = !service.supervisor.live(&record.id).is_stopped();
    if running {
        let killed = service.supervisor.kill(&record.id, ctx.client);
        killed.map_err(devices::run_failure)?;
    }
    let loaded = at_rest(ctx, SnapshotAction::Load, &record, &params.name);
    drop(hold);
    let runs = if running {
        devices::launch(ctx, &record, None, false)
    } else {
        Ok(())
    };
    loaded?;
    runs?;
    Ok(service.info(&record))
}

fn delete(ctx: &Context, params: &SnapshotParams) -> Result<(), Failure> {
    let record = owned(ctx, params, "snapshots.delete")?;
    let _hold = ctx.service.holds.take(&record.id)?;
    let folder = ctx.service.dirs.device(&record.id);
    if luz_snapshot::delete(&folder, &params.name).map_err(from_files)? {
        return Ok(());
    }
    Err(from_files(SnapshotError::NotFound(params.name.clone())))
}

fn owned(ctx: &Context, params: &SnapshotParams, method: &str) -> Result<DeviceRecord, Failure> {
    let record = ctx.resolve(&params.device.0)?;
    ctx.check_owner(&record, params.force, method)?;
    Ok(record)
}

/// Saves or loads a device that is off.
fn at_rest(
    ctx: &Context,
    action: SnapshotAction,
    record: &DeviceRecord,
    name: &str,
) -> Result<SnapshotInfo, Failure> {
    let folder = ctx.service.dirs.device(&record.id);
    let runtime = ctx.service.supervisor.runtime();
    let done = runtime.snapshot(action, &folder, name);
    done.map_err(|error| fail(ErrorKind::Resource, error))
}

fn from_files(error: SnapshotError) -> Failure {
    let kind = match &error {
        SnapshotError::Name(_) => ErrorKind::InvalidParams,
        SnapshotError::NotFound(_) => ErrorKind::NotFound,
        SnapshotError::Incompatible(_) | SnapshotError::Damaged(_) => ErrorKind::Incompatible,
        SnapshotError::Io(_) => ErrorKind::Resource,
    };
    fail(kind, error.to_string())
}

/// A runtime from before the snapshots does not know the call.
fn from_runtime(error: CallError) -> Failure {
    if error.kind == "method_not_found" {
        let message = "the program that runs the device is too old to save it";
        return fail(ErrorKind::NotSupported, message);
    }
    other::lvmp_failure(error)
}
