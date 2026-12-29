// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `images.import`: a user's Android build (ADR 0013), or a system image over an installed one (ADR 0047), into the images
//! folder, then a test boot on a throwaway device whose report stays with the image.

use std::collections::BTreeMap;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use luz_api::protocol::{ErrorKind, Event};
use luz_api::types::common::{DeviceAction, DeviceName, DeviceSelector};
use luz_api::types::devices::{CreateParams, DeviceState, LaunchParams};
use luz_api::types::images::{BootCheck, ImageInfo, ImportParams, ImportProgress};
use luz_config::config::DeviceConfig;
use luz_images::Imported;
use luz_images::source::NoBuild;
use luz_images::system::{self, Base, Refused, Target};
use luz_library::{images, space};

use super::{Context, create, devices, other};
use crate::service::{Failure, fail};

const PROGRESS_EVERY: Duration = Duration::from_millis(500);
/// A first boot of a full Android takes a minute or two on a slow host; past this the check gives up.
const BOOT_LIMIT: Duration = Duration::from_secs(8 * 60);
const POLL: Duration = Duration::from_secs(2);

pub(super) fn import(ctx: &Context, params: ImportParams) -> Result<ImageInfo, Failure> {
    let source = Path::new(&params.path);
    if !source.is_absolute() {
        return Err(fail(ErrorKind::InvalidParams, "the path must be absolute").with_detail("path"));
    }
    let _turn = ctx.service.imports.turn();
    let hub = ctx.service.hub.clone();
    let mut last = Instant::now() - PROGRESS_EVERY;
    let mut progress = |stage: &str, percent: u8| {
        if last.elapsed() >= PROGRESS_EVERY || percent == 100 {
            last = Instant::now();
            let path = params.path.clone();
            hub.broadcast(Event::ImageImportProgress(ImportProgress {
                path,
                stage: stage.into(),
                percent,
            }));
        }
    };
    let images_dir = ctx.service.settings.images_dir.clone();
    std::fs::create_dir_all(&images_dir).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
    let id = params.id.as_deref();
    let imported = match &params.base {
        Some(base) => over_base(ctx, &base.0, source, id, &mut progress)?,
        None => luz_images::import(source, &images_dir, id, &mut progress).map_err(no_build)?,
    };
    if params.check_boot.unwrap_or(true) {
        progress("boot", 0);
        let check = boot_check(ctx, &imported.id);
        images::record_check(&imported.dir, &check)
            .map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
        progress("boot", 100);
    }
    let info = other::images_info(ctx, &imported.id)?;
    ctx.service.hub.broadcast(Event::ImageAdded(info.clone()));
    Ok(info)
}

fn refused(why: String) -> Failure {
    let message = format!("the image cannot be imported: {why}");
    fail(ErrorKind::InvalidParams, message)
}

/// A client asks for the base when `detail` names it, and calls again.
fn no_build(why: NoBuild) -> Failure {
    match why {
        NoBuild::Alone(why) => fail(ErrorKind::InvalidParams, why).with_detail("base"),
        NoBuild::Other(why) => refused(why),
    }
}

/// The system image `source` over the board of the installed image `base`.
fn over_base(
    ctx: &Context,
    base: &str,
    source: &Path,
    id: Option<&str>,
    progress: &mut dyn FnMut(&str, u8),
) -> Result<Imported, Failure> {
    let images_dir = &ctx.service.settings.images_dir;
    let image = images::find(images_dir, base).ok_or_else(|| {
        fail(ErrorKind::NotFound, format!("no image `{base}`")).with_detail("base")
    })?;
    if let Some(made_of) = &image.info.made_of {
        let own = &made_of.base;
        return Err(refused(format!(
            "`{base}` is made of a system image itself: name its base `{own}`"
        )));
    }
    let info = &image.info;
    let _reading = ctx.service.imports.reading(&info.id);
    let base = Base {
        id: &info.id,
        version: &info.version,
        dir: &image.path,
        features: &info.features,
    };
    let room = |bytes: u64| {
        let checked = space::check(images_dir, bytes);
        checked.map_err(|e| format!("it needs {} MB: {e}", bytes.div_ceil(1_000_000)))
    };
    let target = Target {
        images_dir,
        id,
        room: &room,
    };
    system::import(source, &base, &target, progress).map_err(|why| match why {
        Refused::Image(why) => refused(why),
        Refused::Room(why) => {
            let message = format!("the disk of the images has no room for the image: {why}");
            fail(ErrorKind::Resource, message)
        }
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn failed(error: String, stage: Option<String>) -> BootCheck {
    BootCheck {
        boots: false,
        boot_ms: None,
        stage,
        error: Some(error),
        checked_at_ms: now_ms(),
    }
}

/// Boots the image once on a throwaway device (visible to clients while it runs) and deletes the device.
fn boot_check(ctx: &Context, image_id: &str) -> BootCheck {
    let mut name: String = format!("Image check {image_id}");
    name.truncate(64);
    let config: Result<DeviceConfig, _> = serde_json::from_value(serde_json::json!({
        "luz_config": "1.1", "profile": "testing", "image": { "id": image_id }, "network": { "mode": "none" }
    }));
    let Ok(config) = config else {
        return failed("no configuration for the check".into(), None);
    };
    let labels = BTreeMap::from([(
        "luzarix.service/role".to_string(),
        "image-check".to_string(),
    )]);
    let created = match create::create(
        ctx,
        CreateParams {
            name: DeviceName(name),
            labels,
            config,
            prepared: Some(false),
        },
    ) {
        Ok(info) => info,
        Err(error) => return failed(error.message, None),
    };
    let check = watch(ctx, &created.id);
    let action = DeviceAction {
        device: DeviceSelector(created.id),
        force: true,
    };
    let _ = devices::delete(ctx, action);
    check
}

fn watch(ctx: &Context, id: &str) -> BootCheck {
    let start = LaunchParams {
        device: DeviceSelector(id.into()),
        cold: false,
        stop_with_client: false,
    };
    if let Err(error) = devices::start(ctx, &start) {
        return failed(error.message, None);
    }
    let started = Instant::now();
    let mut stage = None;
    loop {
        thread::sleep(POLL);
        let Ok(record) = ctx.service.resolve(id) else {
            return failed("the check device went away".into(), stage);
        };
        let info = ctx.service.info(&record);
        if let Some(progress) = &info.progress {
            stage = Some(progress.stage.clone());
        }
        match info.state {
            DeviceState::Running => {
                return BootCheck {
                    boots: true,
                    boot_ms: info.boot_ms,
                    stage: Some("completed".into()),
                    error: None,
                    checked_at_ms: now_ms(),
                };
            }
            DeviceState::Stopped => {
                return failed(
                    info.error
                        .unwrap_or_else(|| "the device stopped while booting".into()),
                    stage,
                );
            }
            _ if started.elapsed() > BOOT_LIMIT => {
                return failed(
                    format!("not booted in {} minutes", BOOT_LIMIT.as_secs() / 60),
                    stage,
                );
            }
            _ => {}
        }
    }
}
