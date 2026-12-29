// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `devices.diagnose` (1.9, ADR 0045): what the service knows of a device and its computer, put into the bundle beside the
//! files of the device's folder (`luz-diag`). A device that does not answer is a reason to ask for a bundle, so nothing
//! the device fails to say keeps it from being made.

use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use luz_api::protocol::{API_VERSIONS, ErrorKind};
use luz_api::types::diagnose::{
    DiagnoseParams, Diagnosis, DiagnosisFile, DiagnosisGap, TRACE_DURATION_MS, TraceParams,
};
use luz_api::types::host::{CheckParams, HostCheck};
use luz_diag::bundle::{Bundle, Made};
use luz_diag::device::{self, DeviceFolder};
use luz_diag::mask::Mask;
use luz_library::ids::now_ms;
use luz_library::images;
use luz_library::records::DeviceRecord;
use luz_library::runtimes::RuntimeSource;
use luz_platform::system;
use serde_json::{Value, json};

use super::{Context, SERVER, host, other};
use crate::service::{Failure, fail};

/// What a running device is asked, each for a moment only.
const QUESTIONS: &[&str] = &[
    "vm.status",
    "vm.stats",
    "vm.health",
    "agent.health",
    "net.status",
    "net.stats",
];
const QUESTION_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) fn diagnose(ctx: &Context, params: &DiagnoseParams) -> Result<Diagnosis, Failure> {
    let record = ctx.resolve(&params.device.0)?;
    if let Some(trace) = &params.trace
        && !TRACE_DURATION_MS.contains(&trace.duration_ms)
    {
        let message = "a trace is 1 to 60 seconds long";
        return Err(fail(ErrorKind::InvalidParams, message).with_detail("trace.duration_ms"));
    }
    let trace = params
        .trace
        .as_ref()
        .map(|trace| record_trace(ctx, &record.id, trace));
    let host = host::check(ctx, &CheckParams::default());
    let documents = [
        ("versions.json", versions(ctx, &record, &host)),
        ("host.json", json!(host)),
        ("config.json", json!(record.config)),
        ("state.json", state(ctx, &record)),
    ];
    write(ctx, &record, documents, trace, params.memory)
        .map(answer)
        .map_err(|error| {
            fail(ErrorKind::Resource, "the bundle could not be written")
                .with_detail(error.to_string())
        })
}

fn write(
    ctx: &Context,
    record: &DeviceRecord,
    documents: [(&str, Value); 4],
    trace: Option<Result<Vec<PathBuf>, String>>,
    memory: bool,
) -> io::Result<Made> {
    let dirs = &ctx.service.dirs;
    let folder = DeviceFolder {
        path: &dirs.device(&record.id),
        running: !ctx.service.supervisor.live(&record.id).is_stopped(),
        memory,
    };
    // Everything secret is known before the first line is written.
    let mut mask = Mask::new(user_folder().as_deref());
    documents.iter().for_each(|(_, text)| mask.learn(text));
    // A list that cannot be read has no proxies for the device either.
    for proxy in ctx.service.proxies.list.list().unwrap_or_default() {
        let address = proxy.address().unwrap_or_else(|_| proxy.open_address());
        mask.proxy(&address.url());
    }
    folder.teach(&mut mask);
    let mut bundle = Bundle::begin(&dirs.diagnostics(), &record.name, SystemTime::now())?;
    for (name, mut document) in documents {
        mask.document(&mut document);
        bundle.add_document(name, &document)?;
    }
    folder.collect(&mut bundle, &mask)?;
    device::add_service_log(&mut bundle, &mask, &dirs.log(), &record.id)?;
    match trace {
        Some(Ok(files)) => device::add_trace(&mut bundle, &files)?,
        Some(Err(reason)) => bundle.leave_out("trace", mask.text(reason)),
        None => {}
    }
    bundle.finish()
}

fn answer(made: Made) -> Diagnosis {
    let file = |entry: luz_diag::bundle::Entry| DiagnosisFile {
        name: entry.name,
        size_bytes: entry.size_bytes,
    };
    let gap = |entry: luz_diag::bundle::LeftOut| DiagnosisGap {
        name: entry.name,
        reason: entry.reason,
    };
    Diagnosis {
        path: made.path.to_string_lossy().into_owned(),
        size_bytes: made.size_bytes,
        files: made.files.into_iter().map(file).collect(),
        left_out: made.left_out.into_iter().map(gap).collect(),
    }
}

/// The files of a recording made now, or why there is none.
fn record_trace(ctx: &Context, id: &str, trace: &TraceParams) -> Result<Vec<PathBuf>, String> {
    let result = ctx
        .service
        .supervisor
        .call(
            id,
            "agent.trace",
            Some(json!(trace)),
            None,
            other::TRACE_TIMEOUT,
        )
        .map_err(|error| error.message)?;
    let files = ["trace", "host"].map(|member| result[member].as_str().map(PathBuf::from));
    let files: Vec<PathBuf> = files.into_iter().flatten().collect();
    if files.is_empty() {
        return Err("the device named no recording".into());
    }
    Ok(files)
}

/// The device as clients see it, and what it answers about itself.
fn state(ctx: &Context, record: &DeviceRecord) -> Value {
    let mut device = json!(ctx.service.info(record));
    if let Some(members) = device.as_object_mut() {
        // It has a file of its own.
        members.remove("config");
    }
    let mut answers = serde_json::Map::new();
    for method in QUESTIONS {
        let call = ctx
            .service
            .supervisor
            .call(&record.id, method, None, None, QUESTION_TIMEOUT);
        match call {
            Ok(answer) => answers.insert((*method).into(), answer),
            Err(error) => {
                let text = json!({ "error": error.message });
                answers.insert((*method).into(), text);
                // A device that is not there, or does not answer at all, is not asked five times more.
                if matches!(error.kind.as_str(), "vm_state" | "timeout" | "transport") {
                    break;
                }
                None
            }
        };
    }
    json!({ "device": device, "answers": answers })
}

fn versions(ctx: &Context, record: &DeviceRecord, host: &HostCheck) -> Value {
    let service = ctx.service;
    let wanted = &record.config.image;
    let selector = match &wanted.version {
        Some(version) => format!("{}@{version}", wanted.id),
        None => wanted.id.clone(),
    };
    let image = images::find(&service.settings.images_dir, &selector).map(|image| image.info);
    let gpu = host.gpu.chosen;
    let gpu = gpu.and_then(|index| host.gpu.gpus.get(index as usize));
    json!({
        "made_at_ms": now_ms(),
        "service": SERVER,
        "api": API_VERSIONS.last(),
        "lvmp": service.supervisor.lvmp_versions(&record.id),
        "runtime": { "name": service.supervisor.runtime().name(), "pack": pack(ctx, record) },
        "image": image.map(|image| json!({
            "id": image.id, "version": image.version, "android": image.android,
            "variant": image.variant, "features": image.features,
        })),
        "system": {
            "os": std::env::consts::OS, "arch": std::env::consts::ARCH, "build": system::build(),
        },
        "processor": {
            "name": system::processor(),
            "threads": std::thread::available_parallelism().map_or(0, usize::from),
        },
        "gpu": gpu.map(|gpu| json!({
            "name": gpu.name, "driver": gpu.driver, "vulkan": gpu.vulkan,
        })),
    })
}

/// The version of the runtime pack the device started with last: a pack pulled since then is another one.
fn pack(ctx: &Context, record: &DeviceRecord) -> Option<String> {
    let spec = ctx.service.dirs.device(&record.id).join("device.json");
    let started_with = std::fs::read_to_string(spec)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|spec| spec["crosvm"].as_str().map(PathBuf::from))
        .map(RuntimeSource::Settings);
    let pack = started_with.as_ref().unwrap_or(&ctx.service.settings.pack);
    pack.folder().and_then(|(_, version)| version)
}

fn user_folder() -> Option<PathBuf> {
    let variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(variable).map(PathBuf::from)
}
