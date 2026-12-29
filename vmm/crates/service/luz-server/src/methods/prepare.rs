// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! lea/1 1.9 prepared images (ADR 0029): `images.prepare` keeps the disk of a hidden device that finished its first
//! start (`preparing.rs`), `images.prepare_cancel`, `images.prepared_delete`.

use luz_api::protocol::{Call, ErrorKind, Event};
use luz_api::types::common::Empty;
use luz_api::types::images::{ImageInfo, PrepareParams};
use luz_library::images::{self, Image};
use luz_library::prepared;
use serde_json::Value;

use super::create::check_identity;
use super::preparing::Job;
use super::{Context, empty, json, other};
use crate::service::{Failure, fail};

/// Runs a call about prepared images.
pub(super) fn dispatch(ctx: &Context, call: Call) -> Result<Value, Failure> {
    match call {
        Call::ImagesPrepare(params) => json(prepare(ctx, &params)?),
        Call::ImagesPrepareCancel(params) => {
            // By the id alone: the image's folder may be gone meanwhile.
            let id = params.image.0.split('@').next().unwrap_or_default();
            empty(ctx.service.prepares.cancel(id))
        }
        Call::ImagesPreparedDelete(params) => json(delete(ctx, &params.image.0)?),
        _ => Err(fail(
            ErrorKind::InternalError,
            "not a call about prepared images",
        )),
    }
}

fn installed(ctx: &Context, selector: &str) -> Result<Image, Failure> {
    images::find(&ctx.service.settings.images_dir, selector)
        .ok_or_else(|| fail(ErrorKind::NotFound, format!("no image `{selector}`")))
}

pub(super) fn resource(error: std::io::Error) -> Failure {
    fail(ErrorKind::Resource, error.to_string())
}

fn prepare(ctx: &Context, params: &PrepareParams) -> Result<ImageInfo, Failure> {
    let selector = &params.image.0;
    let image = installed(ctx, selector)?;
    let service = ctx.service;
    check_identity(&image)?;
    service.prepares.check_free(&image.info.id)?;
    if !params.again && prepared::find(&service.dirs.prepared(), &image).is_some() {
        return other::images_info(ctx, selector);
    }
    let held = service.records().iter().map(|r| r.adb_port).collect();
    let running = service
        .prepares
        .start(&image.info.id, ctx.client_id, held)?;
    // A connection that ended before the registration above cancelled nothing.
    if !service.hub.connected(ctx.client_id) {
        service.prepares.client_gone(ctx.client_id);
    }
    let result = Job::new(ctx, &image, &running).and_then(|mut job| job.run());
    drop(running);
    // Also after a failure: the event says that the preparation is over.
    let info = updated(ctx, selector);
    result.and(info)
}

fn delete(ctx: &Context, selector: &str) -> Result<Empty, Failure> {
    let image = installed(ctx, selector)?;
    let dir = ctx.service.dirs.prepared();
    {
        let _writing = ctx.service.prepares.writing();
        if prepared::find(&dir, &image).is_none() {
            return Err(
                fail(ErrorKind::NotFound, "the image is not prepared").with_detail(selector)
            );
        }
        prepared::remove(&dir, &image.info.id).map_err(resource)?;
    }
    updated(ctx, selector)?;
    Ok(Empty {})
}

/// The image as it is now, also told to every client.
fn updated(ctx: &Context, selector: &str) -> Result<ImageInfo, Failure> {
    let info = other::images_info(ctx, selector)?;
    ctx.service.hub.broadcast(Event::ImageUpdated(info.clone()));
    Ok(info)
}
