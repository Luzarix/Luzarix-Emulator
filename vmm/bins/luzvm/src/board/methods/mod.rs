// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The LVMP methods of the board's services; the device's own (`vm.status`, `display.*`) are in
//! `luz-device`.

mod audio;
mod biometric;
mod camera;
mod display;
mod guest;
mod input;
mod network;
mod signals;
mod stats;
mod trace;
mod transfer;

use std::sync::Arc;

use luz_agent::{AgentError, AgentErrorKind};
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_control::server::MethodTable;
use luz_signals::error::ErrorKind as SignalsKind;

use super::parts::Parts;

/// Adds the methods of every service to `table`.
pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    input::add(table, parts);
    signals::add(table, parts);
    network::add(table, parts);
    guest::add(table, parts);
    stats::add(table, parts);
    trace::add(table, parts);
    display::add(table, parts);
    audio::add(table, parts);
    biometric::add(table, parts);
    camera::add(table, parts);
    transfer::add(table, parts);
    let render = parts.power.render.clone();
    table.watch_calls(drives, move || render.call());
}

/// Whether a client that calls `method` works with the device (ADR 0030): it is not idle then, even when nobody watches
/// its screen. Asking how it is does not count: programs do that every few seconds, and
/// a trace shows the device as it is.
fn drives(method: &str) -> bool {
    let asks = [".status", ".stats", ".health", ".trace"];
    let asks = asks.iter().any(|end| method.ends_with(end));
    !asks && !method.starts_with("dev.") && method != "vm.power_mode.set"
}

fn invalid(message: impl Into<String>) -> ErrorObject {
    ErrorObject::new(ErrorKind::InvalidParams, message)
}

/// An error of the signal services.
fn service_error(error: luz_signals::Error) -> ErrorObject {
    let kind = match error.kind {
        SignalsKind::InvalidParams => ErrorKind::InvalidParams,
        SignalsKind::NotSupported => ErrorKind::NotSupported,
        SignalsKind::VmState => ErrorKind::VmState,
        SignalsKind::Busy => ErrorKind::Busy,
        SignalsKind::NotFound => ErrorKind::NotFound,
        SignalsKind::GuestUnavailable => ErrorKind::GuestUnavailable,
        SignalsKind::Io => ErrorKind::InternalError,
    };
    ErrorObject::new(kind, error.message)
}

/// The detail of a refusal because the image has no agent (ADR 0047).
const NO_AGENT: &str = "no_agent";

/// An error of the agent; a service of the guest that is not up yet is the guest not answering.
fn agent_error(error: AgentError) -> ErrorObject {
    let absent = error.is_absent();
    let kind = match error.kind {
        AgentErrorKind::NotSupported => ErrorKind::NotSupported,
        AgentErrorKind::InvalidParams => ErrorKind::InvalidParams,
        AgentErrorKind::GuestUnavailable | AgentErrorKind::Unavailable => {
            ErrorKind::GuestUnavailable
        }
        AgentErrorKind::NotFound => ErrorKind::NotFound,
        _ => ErrorKind::InternalError,
    };
    let refusal = ErrorObject::new(kind, error.message);
    if absent {
        return refusal.with_detail(NO_AGENT);
    }
    refusal
}
