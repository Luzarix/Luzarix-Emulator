// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! lea/1 1.8 downloads (ADR 0028): `catalog.list`, `images.pull`, `runtime.list`, `runtime.pull`, `pull.cancel`.

use std::path::{Path, PathBuf};

use luz_api::protocol::{Call, ErrorKind, Event};
use luz_api::types::catalog::{
    Catalog, CatalogItem, PackKind, PullImageParams, PullRuntimeParams, RuntimeInUse, RuntimeInfo,
    RuntimeList, RuntimeOrigin,
};
use luz_api::types::common::{Arch, Empty};
use luz_api::types::images::ImageInfo;
use luz_api::types::session::HostOs;
use luz_fetch::catalog::Item;
use luz_fetch::{Fetcher, find};
use luz_library::downloads::Downloads;
use luz_library::images;
use luz_library::runtimes::{InstalledPack, RuntimeSource, runtimes};
use serde_json::Value;

use super::{Context, json, other};
use crate::pulls::{Reporter, failure, fetcher};
use crate::service::{Failure, fail};

/// Runs a download call.
pub(super) fn dispatch(ctx: &Context, call: Call) -> Result<Value, Failure> {
    match call {
        Call::CatalogList(params) => json(catalog_list(ctx, params.refresh)?),
        Call::ImagesPull(params) => json(images_pull(ctx, &params)?),
        Call::RuntimeList => json(runtime_list(ctx)),
        Call::RuntimePull(params) => json(runtime_pull(ctx, &params)?),
        Call::PullCancel(params) => {
            ctx.service.pulls.cancel(&params.item)?;
            json(Empty {})
        }
        _ => Err(fail(ErrorKind::InternalError, "not a download call")),
    }
}

fn packs_dir(ctx: &Context) -> PathBuf {
    Downloads::runtime_packs_dir(&ctx.service.dirs.data)
}

/// This host as catalog items name it.
fn host() -> (&'static str, &'static str) {
    let os = if cfg!(windows) { "windows" } else { "macos" };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    (os, arch)
}

fn catalog_list(ctx: &Context, refresh: bool) -> Result<Catalog, Failure> {
    let fetcher = fetcher(ctx)?;
    let (catalog, fetched_at_ms) = ctx.service.pulls.catalog(&fetcher, refresh)?;
    let items = catalog
        .doc
        .items
        .iter()
        .map(|item| catalog_item(ctx, item))
        .collect();
    Ok(Catalog {
        source: fetcher.source().into(),
        release: catalog.doc.release.clone(),
        channel: catalog
            .doc
            .channel
            .clone()
            .unwrap_or_else(|| "stable".into()),
        fetched_at_ms,
        items,
    })
}

fn catalog_item(ctx: &Context, item: &Item) -> CatalogItem {
    let image = item.kind == "image";
    let installed = if image {
        images::find(
            &ctx.service.settings.images_dir,
            &format!("{}@{}", item.id, item.version),
        )
        .is_some()
    } else {
        packs_dir(ctx)
            .join(&item.version)
            .join("pack.json")
            .is_file()
    };
    CatalogItem {
        kind: if image {
            PackKind::Image
        } else {
            PackKind::Runtime
        },
        id: item.id.clone(),
        version: item.version.clone(),
        description: item.description.clone(),
        os: match item.platform.os.as_deref() {
            Some("windows") => Some(HostOs::Windows),
            Some("macos") => Some(HostOs::Macos),
            _ => None,
        },
        arch: if item.platform.arch == "arm64" {
            Arch::Arm64
        } else {
            Arch::X86_64
        },
        android: item.android.as_ref().map(|a| a.version.clone()),
        api_level: item.android.as_ref().map(|a| a.api_level),
        requires_runtime: item.requires.as_ref().and_then(|r| r.runtime.clone()),
        size_bytes: item.size_bytes,
        download_bytes: item.download_bytes,
        installed,
    }
}

/// The catalog item to pull: `not_found` when the newest release does not list it.
fn chosen(
    ctx: &Context,
    fetcher: &Fetcher,
    kind: &str,
    id: Option<&str>,
    version: Option<&str>,
) -> Result<(luz_fetch::catalog::Catalog, Item), Failure> {
    let platform = (kind == "runtime").then(host);
    let pick =
        |catalog: &luz_fetch::catalog::Catalog| find(catalog, kind, id, version, platform).cloned();
    let (catalog, _) = ctx.service.pulls.catalog(fetcher, false)?;
    if let Ok(item) = pick(&catalog) {
        return Ok((catalog, item));
    }
    // The kept catalog may be older than the release the client saw: ask once more.
    let (catalog, _) = ctx.service.pulls.catalog(fetcher, true)?;
    let item = pick(&catalog).map_err(|e| fail(ErrorKind::NotFound, e.message))?;
    Ok((catalog, item))
}

fn images_pull(ctx: &Context, params: &PullImageParams) -> Result<ImageInfo, Failure> {
    let fetcher = fetcher(ctx)?;
    let (catalog, item) = chosen(
        ctx,
        &fetcher,
        "image",
        Some(&params.image),
        params.version.as_deref(),
    )?;
    let selector = format!("{}@{}", item.id, item.version);
    if let Ok(info) = other::images_info(ctx, &selector) {
        return Ok(info);
    }
    ctx.service.prepares.check_free(&item.id)?;
    ctx.service.imports.check_free(&item.id)?;
    let in_use = ctx.service.supervisor.running();
    let users = ctx
        .service
        .records()
        .into_iter()
        .filter(|r| r.config.image.id == item.id && in_use.contains(&r.id))
        .count();
    if users > 0 {
        return Err(fail(
            ErrorKind::Conflict,
            "running devices use another version of the image",
        )
        .with_detail(format!("{users} devices")));
    }
    let images_dir = ctx.service.settings.images_dir.clone();
    std::fs::create_dir_all(&images_dir).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
    install(
        ctx,
        &fetcher,
        &catalog,
        &item,
        PackKind::Image,
        &images_dir.join(&item.id),
    )?;
    other::forget_prepared(ctx, &item.id);
    let info = other::images_info(ctx, &selector)?;
    ctx.service.hub.broadcast(Event::ImageAdded(info.clone()));
    Ok(info)
}

fn runtime_pull(ctx: &Context, params: &PullRuntimeParams) -> Result<RuntimeInfo, Failure> {
    let fetcher = fetcher(ctx)?;
    let (catalog, item) = chosen(ctx, &fetcher, "runtime", None, params.version.as_deref())?;
    let dir = packs_dir(ctx);
    let installed = |dir: &Path| {
        runtimes(dir)
            .into_iter()
            .find(|pack| pack.version == item.version)
    };
    if let Some(pack) = installed(&dir) {
        return Ok(runtime_info(ctx, &pack));
    }
    std::fs::create_dir_all(&dir).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
    install(
        ctx,
        &fetcher,
        &catalog,
        &item,
        PackKind::Runtime,
        &dir.join(&item.version),
    )?;
    // The kept GPU check was made without this pack, or with another one.
    if let Ok(mut kept) = ctx.service.host_check.lock() {
        *kept = None;
    }
    installed(&dir)
        .map(|pack| runtime_info(ctx, &pack))
        .ok_or_else(|| {
            fail(
                ErrorKind::InternalError,
                "the runtime pack is not readable after its install",
            )
        })
}

/// One pull at a time per item, reported as `pull.progress`.
fn install(
    ctx: &Context,
    fetcher: &Fetcher,
    catalog: &luz_fetch::catalog::Catalog,
    item: &Item,
    kind: PackKind,
    target: &Path,
) -> Result<(), Failure> {
    let name = format!("{}@{}", item.id, item.version);
    let running = ctx.service.pulls.start(&name, ctx.client_id)?;
    // A connection that ended before the registration above cancelled nothing.
    if !ctx.service.hub.connected(ctx.client_id) {
        ctx.service.pulls.client_gone(ctx.client_id);
    }
    let mut reporter = Reporter::new(ctx, &name, kind);
    fetcher
        .pull(
            catalog,
            item,
            target,
            &running.cancel,
            &mut |stage, done, total| reporter.report(stage, done, total),
        )
        .map_err(failure)
}

/// The installed packs, and the one devices start with now.
fn runtime_list(ctx: &Context) -> RuntimeList {
    let runtimes = runtimes(&packs_dir(ctx))
        .iter()
        .map(|pack| runtime_info(ctx, pack))
        .collect();
    RuntimeList {
        runtimes,
        in_use: in_use(&ctx.service.settings.pack),
    }
}

fn in_use(source: &RuntimeSource) -> Option<RuntimeInUse> {
    let origin = match source {
        RuntimeSource::Installed(_) => RuntimeOrigin::Installed,
        RuntimeSource::Settings(_) => RuntimeOrigin::Settings,
        RuntimeSource::Development(_) => RuntimeOrigin::Development,
    };
    let (path, version) = source.folder()?;
    Some(RuntimeInUse {
        origin,
        path: path.to_string_lossy().into_owned(),
        version,
    })
}

fn runtime_info(ctx: &Context, pack: &InstalledPack) -> RuntimeInfo {
    RuntimeInfo {
        in_use: ctx.service.settings.crosvm().as_ref() == Some(&pack.crosvm),
        id: pack.id.clone(),
        version: pack.version.clone(),
        path: pack.path.to_string_lossy().into_owned(),
        size_bytes: pack.size_bytes,
        installed_at_ms: pack.installed_at_ms,
    }
}
