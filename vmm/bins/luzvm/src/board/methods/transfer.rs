// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `app.install`, `file.put`, `transfer.cancel` (LVMP 1.12, ADR 0032): files of this computer into the device.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use luz_agent::transfer::{self, Route, TransferError, Watch};
use luz_agent::{AgentClient, AgentError, AgentErrorKind, TRANSFER_PORT};
use luz_control::protocol::types::common::Empty;
use luz_control::protocol::types::transfer::{
    AppInstallParams, AppInstallResult, FilePutParams, FilePutResult, TransferId, TransferProgress,
};
use luz_control::protocol::{ErrorKind, ErrorObject, Event};
use luz_control::server::MethodTable;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::super::host_files;
use super::super::parts::{Parts, lock};
use super::{NO_AGENT, invalid};

/// More APKs than any app has splits.
const FILES_LIMIT: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Work {
    Install,
    Copy,
}

struct Running {
    work: Work,
    cancelled: Arc<AtomicBool>,
}

/// The transfers that run: one installation and one copy at a time, each cancellable by its name.
#[derive(Default)]
struct Transfers {
    running: Mutex<HashMap<String, Running>>,
    ids: AtomicU64,
}

/// A running transfer's place; it is free again when this goes.
struct Place {
    transfers: Arc<Transfers>,
    id: String,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Place {
    fn drop(&mut self) {
        lock(&self.transfers.running).remove(&self.id);
    }
}

impl Transfers {
    fn take(self: &Arc<Self>, work: Work, request: Option<String>) -> Result<Place, ErrorObject> {
        let number = self.ids.fetch_add(1, Ordering::Relaxed);
        let id = request.unwrap_or_else(|| format!("transfer-{number}"));
        let mut running = lock(&self.running);
        if running.contains_key(&id) || running.values().any(|other| other.work == work) {
            let message = match work {
                Work::Install => "another installation is running",
                Work::Copy => "another file is being copied",
            };
            return Err(ErrorObject::new(ErrorKind::Busy, message));
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let entry = Running {
            work,
            cancelled: cancelled.clone(),
        };
        running.insert(id.clone(), entry);
        Ok(Place {
            transfers: self.clone(),
            id,
            cancelled,
        })
    }

    fn cancel(&self, id: &str) -> Result<Empty, ErrorObject> {
        let running = lock(&self.running);
        let found = running.get(id);
        let found = found
            .ok_or_else(|| ErrorObject::new(ErrorKind::NotFound, format!("no transfer {id}")))?;
        found.cancelled.store(true, Ordering::Release);
        Ok(Empty {})
    }
}

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let transfers = Arc::new(Transfers::default());
    let (device, places) = (parts.clone(), transfers.clone());
    table.add_params("app.install", move |params: AppInstallParams| {
        install(&device, &places, params)
    });
    let (device, places) = (parts.clone(), transfers.clone());
    table.add_params("file.put", move |params: FilePutParams| {
        put(&device, &places, &params.file, params.request)
    });
    table.add_params("transfer.cancel", move |params: TransferId| {
        transfers.cancel(&params.id)
    });
}

fn install(
    parts: &Parts,
    transfers: &Arc<Transfers>,
    params: AppInstallParams,
) -> Result<AppInstallResult, ErrorObject> {
    if params.files.is_empty() || params.files.len() > FILES_LIMIT {
        return Err(invalid("files must name 1 to 64 APKs"));
    }
    let files = params.files.iter().map(|path| host_files::open_apk(path));
    let files = files.collect::<Result<Vec<_>, _>>()?;
    let place = transfers.take(Work::Install, params.request)?;
    let progress = |name: &str, percent: u8| tell(parts, &place.id, name, percent);
    let watch = Watch {
        cancelled: &place.cancelled,
        progress: &progress,
    };
    let own = parts.own_session(TRANSFER_PORT);
    result(transfer::install(route(parts, &own), files, &watch))
}

fn put(
    parts: &Parts,
    transfers: &Arc<Transfers>,
    path: &str,
    request: Option<String>,
) -> Result<FilePutResult, ErrorObject> {
    let mut file = host_files::open(path)?;
    file.name = host_files::device_name(&file.name);
    let place = transfers.take(Work::Copy, request)?;
    let progress = |name: &str, percent: u8| tell(parts, &place.id, name, percent);
    let watch = Watch {
        cancelled: &place.cancelled,
        progress: &progress,
    };
    let own = parts.own_session(TRANSFER_PORT);
    result(transfer::put(route(parts, &own), file, &watch))
}

fn route<'a>(parts: &'a Parts, own: &'a AgentClient) -> Route<'a> {
    Route {
        shared: parts.agent.as_ref(),
        own,
    }
}

fn tell(parts: &Parts, id: &str, name: &str, percent: u8) {
    if let Some(device) = parts.slot.get() {
        let progress = TransferProgress {
            id: id.to_string(),
            name: name.to_string(),
            percent,
        };
        device.notifier.notify(Event::TransferProgress(progress));
    }
}

/// The agent's answer as the method's result, or what went wrong as an LVMP error.
fn result<T: DeserializeOwned>(ended: Result<Value, TransferError>) -> Result<T, ErrorObject> {
    let value = ended.map_err(refusal)?;
    serde_json::from_value(value).map_err(|error| {
        let message = "the agent's answer was not understood";
        ErrorObject::new(ErrorKind::InternalError, message).with_detail(error.to_string())
    })
}

fn refusal(error: TransferError) -> ErrorObject {
    match error {
        TransferError::Cancelled => {
            ErrorObject::new(ErrorKind::VmState, "the transfer was cancelled")
                .with_detail("cancelled")
        }
        TransferError::Read(message) => ErrorObject::new(ErrorKind::InvalidParams, message),
        TransferError::Agent(error) => agent_refusal(error),
    }
}

/// An error of the agent in a call an older image does not know.
pub(super) fn agent_refusal(error: AgentError) -> ErrorObject {
    let (kind, detail) = match &error.kind {
        AgentErrorKind::NotSupported if error.is_absent() => {
            (ErrorKind::NotSupported, Some(NO_AGENT))
        }
        AgentErrorKind::NotSupported => {
            let message = "the device's image is too old for this: it needs a newer image";
            return ErrorObject::new(ErrorKind::NotSupported, message).with_detail("old_image");
        }
        AgentErrorKind::GuestUnavailable | AgentErrorKind::Unavailable => {
            (ErrorKind::GuestUnavailable, None)
        }
        AgentErrorKind::InvalidParams => (ErrorKind::InvalidParams, None),
        AgentErrorKind::Other(kind) if kind == "refused" => (ErrorKind::VmState, Some("refused")),
        AgentErrorKind::Other(kind) if kind == "busy" => (ErrorKind::Busy, None),
        AgentErrorKind::Other(kind) if kind == "no_space" => (ErrorKind::Resource, None),
        _ => (ErrorKind::InternalError, None),
    };
    let refusal = ErrorObject::new(kind, error.message);
    match detail {
        Some(detail) => refusal.with_detail(detail),
        None => refusal,
    }
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
