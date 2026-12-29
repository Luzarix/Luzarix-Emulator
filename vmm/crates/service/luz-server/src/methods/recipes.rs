// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `layers.check`, `layers.build`, `layers.build_cancel` (lea/1 1.9, ADR 0033): a layer from a recipe of the user.

use std::path::Path;
use std::sync::{MutexGuard, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use luz_api::protocol::{Call, ErrorKind, Event};
use luz_api::types::common::{Arch, ImageSelector};
use luz_api::types::layers::{AddProgress, LayerInfo};
use luz_api::types::recipes::{
    AppInstall, BuildParams, RecipeApp, RecipeNote, RecipeParams, RecipeReport,
};
use luz_layers::recipe::{self, FILE, Facts, Install, Note, Plan, Source};
use luz_library::{images, layers, space};
use serde_json::Value;

use super::layers::{BUILDING, PROGRESS_EVERY, host_arch, info_of, removed, setup};
use super::{Context, empty, json};
use crate::builds::Building;
use crate::service::{Failure, fail};

const POLL: Duration = Duration::from_millis(100);

/// Runs a call about recipes.
pub(super) fn dispatch(ctx: &Context, call: Call) -> Result<Value, Failure> {
    match call {
        Call::LayersCheck(params) => json(check(ctx, &params)?),
        Call::LayersBuild(params) => json(build(ctx, &params)?),
        Call::LayersBuildCancel(params) => empty(ctx.service.builds.cancel(&params.path)),
        _ => Err(fail(ErrorKind::InternalError, "not a call about recipes")),
    }
}

fn open(path: &str) -> Result<Result<Source, Note>, Failure> {
    let folder = Path::new(path);
    if !folder.is_absolute() || !folder.is_dir() {
        let text = "no folder at this absolute path";
        return Err(fail(ErrorKind::InvalidParams, text).with_detail("path"));
    }
    Ok(Source::open(folder))
}

fn arch_name(arch: Arch) -> &'static str {
    match arch {
        Arch::Arm64 => "arm64",
        Arch::X86_64 => "x86_64",
    }
}

/// What the image of the call, or else of the recipe, says about the recipe's parts.
fn facts(ctx: &Context, source: &Source, image: Option<&ImageSelector>) -> Facts {
    let selector = image.map(|i| &i.0).or(source.recipe.image.as_ref());
    let unnamed = Facts {
        arch: arch_name(host_arch()).into(),
        ..Facts::default()
    };
    let Some(selector) = selector else {
        return unnamed;
    };
    let Some(image) = images::find(&ctx.service.settings.images_dir, selector) else {
        return Facts {
            missing: Some(selector.clone()),
            ..unnamed
        };
    };
    let has = |feature: &str| Some(image.info.features.iter().any(|f| f == feature));
    let removes = !source.recipe.remove.is_empty();
    Facts {
        arch: arch_name(image.info.arch).into(),
        api_level: image.info.api_level,
        image: Some(image.info.id.clone()),
        missing: None,
        app_folders: removes.then(|| luz_images::app_folders(&image.path)),
        mounts_layers: has("layers"),
        applies_setup: has("layer_setup"),
    }
}

fn notes(notes: Vec<Note>) -> Vec<RecipeNote> {
    let note = |note: Note| RecipeNote {
        line: u32::try_from(note.line).unwrap_or(u32::MAX),
        member: note.member,
        message: note.message,
    };
    notes.into_iter().map(note).collect()
}

fn check(ctx: &Context, params: &RecipeParams) -> Result<RecipeReport, Failure> {
    let source = match open(&params.path)? {
        Ok(source) => source,
        Err(note) => {
            return Ok(RecipeReport {
                name: String::new(),
                problems: notes(vec![note]),
                warnings: Vec::new(),
                apps: Vec::new(),
                files: 0,
                removed: Vec::new(),
                scripts: Vec::new(),
                setup: Vec::new(),
                size_bytes: 0,
            });
        }
    };
    let plan = source.plan(&facts(ctx, &source, params.image.as_ref()));
    Ok(report(&source, plan))
}

fn report(source: &Source, plan: Plan) -> RecipeReport {
    let app = |app: &recipe::App| RecipeApp {
        package: app.package.clone(),
        version_name: app.version_name.clone(),
        install: match app.install {
            Install::System => AppInstall::System,
            Install::Privileged => AppInstall::Privileged,
            Install::User => AppInstall::User,
        },
    };
    RecipeReport {
        name: source.recipe.name.clone(),
        apps: plan.apps.iter().map(app).collect(),
        files: plan.file_count() as u32,
        removed: removed(&plan.removed),
        scripts: plan.script_names(),
        setup: setup(&source.setup_parts()),
        size_bytes: plan.size_bytes,
        problems: notes(plan.problems),
        warnings: notes(plan.warnings),
    }
}

/// The refusals, a line for each: `recipe.json:12: files[1].to: …`.
fn refused(notes: Vec<Note>) -> Failure {
    let lines: Vec<String> = notes
        .into_iter()
        .map(|note| {
            let member = if note.member.is_empty() {
                String::new()
            } else {
                format!("{}: ", note.member)
            };
            format!("{FILE}:{}: {member}{}", note.line, note.message)
        })
        .collect();
    fail(
        ErrorKind::InvalidParams,
        "the recipe cannot be made a layer",
    )
    .with_detail(lines.join("\n"))
}

fn cancelled() -> Failure {
    fail(ErrorKind::Cancelled, "the build was cancelled")
}

/// Waits for the end of another layer build; a cancelled call does not wait on.
fn turn(building: &Building) -> Result<MutexGuard<'static, ()>, Failure> {
    loop {
        if building.cancelled() {
            return Err(cancelled());
        }
        match BUILDING.try_lock() {
            Ok(turn) => return Ok(turn),
            // Nothing is kept under the lock that a failed build could leave broken.
            Err(TryLockError::Poisoned(turn)) => return Ok(turn.into_inner()),
            Err(TryLockError::WouldBlock) => thread::sleep(POLL),
        }
    }
}

fn build(ctx: &Context, params: &BuildParams) -> Result<LayerInfo, Failure> {
    let service = ctx.service;
    let building = service.builds.start(&params.path, ctx.client_id)?;
    // A connection that ended before the registration above cancelled nothing.
    if !service.hub.connected(ctx.client_id) {
        service.builds.client_gone(ctx.client_id);
    }
    let _turn = turn(&building)?;
    let source = open(&params.path)?.map_err(|note| refused(vec![note]))?;
    let mut progress = progress(ctx, params, &building);
    progress("check", 0);
    let facts = facts(ctx, &source, params.image.as_ref());
    let plan = source.plan(&facts);
    if !plan.problems.is_empty() {
        return Err(refused(plan.problems));
    }
    let resource = |e: std::io::Error| fail(ErrorKind::Resource, e.to_string());
    let root = service.dirs.layers();
    std::fs::create_dir_all(&root).map_err(resource)?;
    // The files, unpacked, and then the image of them.
    space::check(&root, plan.size_bytes.saturating_mul(2)).map_err(resource)?;
    let name = params.name.as_ref().unwrap_or(&source.recipe.name).clone();
    let id = layers::free_id(&root, &name);
    let dir = root.join(&id.0);
    let result = recipe::build(&source, &facts, &plan, &dir, &mut progress);
    let stored = result
        .map_err(|failure| match failure {
            recipe::Failure::Cancelled => cancelled(),
            recipe::Failure::Refused(notes) => refused(notes),
            recipe::Failure::Other(reason) => fail(ErrorKind::Resource, reason),
        })
        .and_then(|built| {
            let info = info_of(built, id, name);
            layers::store(&root, &info).map_err(resource)?;
            Ok(info)
        });
    let info = stored.inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&dir);
    })?;
    service.hub.broadcast(Event::LayerAdded(info.clone()));
    Ok(info)
}

/// `layer.add_progress` on every new stage and at its end, else at most twice a second; `true` once the build is cancelled.
fn progress<'a>(
    ctx: &'a Context,
    params: &'a BuildParams,
    building: &'a Building,
) -> impl FnMut(&str, u8) -> bool + 'a {
    let mut last: Option<(String, Instant)> = None;
    move |stage, percent| {
        let quiet = last
            .as_ref()
            .is_some_and(|(before, at)| before == stage && at.elapsed() < PROGRESS_EVERY);
        if !quiet || percent == 100 {
            last = Some((stage.to_string(), Instant::now()));
            let event = AddProgress {
                path: params.path.clone(),
                stage: stage.into(),
                percent,
            };
            ctx.service.hub.broadcast(Event::LayerAddProgress(event));
        }
        building.cancelled()
    }
}
