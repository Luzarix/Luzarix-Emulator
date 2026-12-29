// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `layers.refresh` (lea/1 1.3, ADR 0016): a new layer from a layer and the newer versions of its apps that updated
//! themselves on a running device that uses it. The device's APKs come through LVMP 1.7 `agent.package.*`.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use luz_api::protocol::{ErrorKind, Event};
use luz_api::types::common::Arch;
use luz_api::types::devices::DeviceState;
use luz_api::types::layers::{AddProgress, LayerInfo, LayerSource, RefreshParams};
use luz_layers::refresh;
use luz_library::layers::{self, Layer};
use serde_json::{Value, json};

use super::Context;
use super::layer_names::{base_name, today};
use super::layers::{BUILDING, PROGRESS_EVERY, info_of};
use crate::service::{Failure, fail};

const CALL_TIMEOUT: Duration = Duration::from_secs(60);
const CHUNK: u64 = 256 * 1024;
/// Numbers the LVMP calls of refreshes (their `request_id`s).
static CALLS: AtomicU64 = AtomicU64::new(1);

pub(super) fn refresh(ctx: &Context, params: RefreshParams) -> Result<LayerInfo, Failure> {
    let root = ctx.service.dirs.layers();
    let layer = layers::find(&root, &params.layer.0).ok_or_else(|| {
        fail(
            ErrorKind::NotFound,
            format!("no layer `{}`", params.layer.0),
        )
    })?;
    if layer.info.recipe.is_some() {
        let text = "the layer was made from a recipe: change the recipe and build it again";
        return Err(fail(ErrorKind::InvalidParams, text).with_detail("layer"));
    }
    let record = ctx.resolve(&params.device.0)?;
    if !record.config.layers.contains(&layer.info.id.0) {
        return Err(fail(
            ErrorKind::InvalidParams,
            "the device does not use the layer",
        )
        .with_detail("device"));
    }
    if ctx.service.supervisor.live(&record.id).state != DeviceState::Running {
        return Err(fail(
            ErrorKind::VmState,
            "the device must run: its apps are read from it",
        ));
    }
    let _building = BUILDING
        .lock()
        .map_err(|_| fail(ErrorKind::InternalError, "a layer build failed"))?;
    let name = params
        .name
        .clone()
        .unwrap_or_else(|| format!("{} {}", base_name(&layer.info.name), today()));
    let id = layers::free_id(&root, &name);
    let dir = root.join(&id.0);
    let work = root.join(format!("{}.refresh", id.0));
    let _ = fs::remove_dir_all(&work);
    let built = rebuild(ctx, &record.id, &layer, &work, &dir);
    let _ = fs::remove_dir_all(&work);
    let built = built.inspect_err(|_| {
        let _ = fs::remove_dir_all(&dir);
    })?;
    let mut info = info_of(built, id, name);
    // The tree carries no target of its own: the new layer is for what the old one was for.
    info.arch = layer.info.arch;
    info.api_level = layer.info.api_level;
    info.source = LayerSource {
        name: format!("{} + device {}", layer.info.id.0, record.name),
        sha256: None,
    };
    layers::store(&root, &info).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
    ctx.service.hub.broadcast(Event::LayerAdded(info.clone()));
    Ok(info)
}

/// The layer's tree with the device's newer APKs, built into `dir`.
fn rebuild(
    ctx: &Context,
    device: &str,
    layer: &Layer,
    work: &Path,
    dir: &Path,
) -> Result<luz_layers::Built, Failure> {
    let mut progress = Progress::new(ctx, &layer.info.id.0);
    let tree = work.join("tree");
    luz_layers::erofs::extract(&layer.image(), &tree).map_err(|e| {
        fail(
            ErrorKind::InternalError,
            format!("the layer cannot be read: {e}"),
        )
    })?;
    let folders = refresh::app_folders(&tree, &|apk| {
        luz_layers::apk::read(apk).ok().map(|m| m.package)
    });
    let arch = match layer.info.arch {
        Arch::Arm64 => "arm64",
        Arch::X86_64 => "x86_64",
    };
    let packages = &layer.info.packages;
    let mut updated = 0;
    for (index, package) in packages.iter().enumerate() {
        progress.send("pull", (index * 100 / packages.len().max(1)) as u8);
        let Some(folder) = folders.get(package) else {
            continue;
        };
        let Some(files) = updated_files(ctx, device, package)? else {
            continue;
        };
        let target = work.join("pulled").join(package);
        fs::create_dir_all(&target).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
        let mut paths = Vec::new();
        for (file, size) in files {
            let path = target.join(&file);
            pull(ctx, device, package, &file, size, &path)?;
            paths.push(path);
        }
        refresh::replace(folder, &paths, arch).map_err(|e| fail(ErrorKind::InternalError, e))?;
        updated += 1;
    }
    if updated == 0 {
        return Err(fail(
            ErrorKind::InvalidParams,
            "no app of the layer updated itself on the device",
        ));
    }
    luz_layers::build(&tree, dir, &mut |stage, percent| {
        progress.send(stage, percent)
    })
    .map_err(|e| {
        fail(
            ErrorKind::InvalidParams,
            "the refreshed tree cannot be made a layer",
        )
        .with_detail(e)
    })
}

/// The APKs of `package` on the device (`base.apk` first) when they are an update; `None` when the device runs the
/// layer's own version or does not have the app.
fn updated_files(
    ctx: &Context,
    device: &str,
    package: &str,
) -> Result<Option<Vec<(String, u64)>>, Failure> {
    let answer = match call_raw(
        ctx,
        device,
        "agent.package.files",
        json!({ "package": package }),
    ) {
        Ok(answer) => answer,
        Err((kind, _)) if kind == "not_found" => return Ok(None),
        Err((kind, message)) => return Err(failure(&kind, "agent.package.files", &message)),
    };
    if !answer["updated"].as_bool().unwrap_or(false) {
        return Ok(None);
    }
    let mut files: Vec<(String, u64)> = answer["files"]
        .as_array()
        .map(|files| {
            files
                .iter()
                .filter_map(|f| Some((f["name"].as_str()?.to_string(), f["size"].as_u64()?)))
                .collect()
        })
        .unwrap_or_default();
    files.sort_by_key(|(name, _)| name != "base.apk");
    Ok(Some(files))
}

/// One APK of the device, read part by part.
fn pull(
    ctx: &Context,
    device: &str,
    package: &str,
    file: &str,
    size: u64,
    path: &PathBuf,
) -> Result<(), Failure> {
    let mut out = File::create(path).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
    let mut offset = 0;
    loop {
        let params = json!({ "package": package, "file": file, "offset": offset, "length": CHUNK });
        let chunk = call(ctx, device, "agent.package.read", params)?;
        let data = refresh::decode_base64(chunk["data"].as_str().unwrap_or_default()).ok_or_else(
            || {
                fail(
                    ErrorKind::InternalError,
                    "the device sent a part that is not base64",
                )
            },
        )?;
        out.write_all(&data)
            .map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
        offset += data.len() as u64;
        if chunk["eof"].as_bool().unwrap_or(true) || data.is_empty() {
            break;
        }
    }
    if offset != size {
        return Err(fail(
            ErrorKind::InternalError,
            format!("{package}/{file}: {offset} of {size} bytes"),
        ));
    }
    Ok(())
}

/// One LVMP call to the device; the error's kind (LVMP `data.kind`) and message. Each call has a `request_id` of its
/// own, derived from the refresh's: LVMP answers a repeated id with the stored answer of the first call.
fn call_raw(
    ctx: &Context,
    device: &str,
    method: &str,
    params: Value,
) -> Result<Value, (String, String)> {
    let number = CALLS.fetch_add(1, Ordering::Relaxed);
    let request_id = ctx
        .request_id
        .map(|id| format!("{}.{number}", &id[..id.len().min(40)]));
    ctx.service
        .supervisor
        .call(
            device,
            method,
            Some(params),
            request_id.as_deref(),
            CALL_TIMEOUT,
        )
        .map_err(|error| {
            let kind = error
                .error
                .as_ref()
                .and_then(|e| e["data"]["kind"].as_str())
                .unwrap_or(error.kind.as_str())
                .to_string();
            (kind, error.message)
        })
}

fn call(ctx: &Context, device: &str, method: &str, params: Value) -> Result<Value, Failure> {
    call_raw(ctx, device, method, params)
        .map_err(|(kind, message)| failure(&kind, method, &message))
}

fn failure(kind: &str, method: &str, message: &str) -> Failure {
    if kind == "vm_state" {
        fail(ErrorKind::VmState, "the device is not running")
    } else {
        fail(ErrorKind::InternalError, format!("{method}: {message}")).with_detail(kind)
    }
}

/// `layer.add_progress` of the refresh, at most twice a second; `path` is the source layer's id.
struct Progress<'a> {
    ctx: &'a Context<'a>,
    layer: String,
    last: Instant,
}

impl<'a> Progress<'a> {
    fn new(ctx: &'a Context<'a>, layer: &str) -> Self {
        Progress {
            ctx,
            layer: layer.into(),
            last: Instant::now() - PROGRESS_EVERY,
        }
    }

    fn send(&mut self, stage: &str, percent: u8) {
        if self.last.elapsed() >= PROGRESS_EVERY || percent == 100 {
            self.last = Instant::now();
            self.ctx
                .service
                .hub
                .broadcast(Event::LayerAddProgress(AddProgress {
                    path: self.layer.clone(),
                    stage: stage.into(),
                    percent,
                }));
        }
    }
}
