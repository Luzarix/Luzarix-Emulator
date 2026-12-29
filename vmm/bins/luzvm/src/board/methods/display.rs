// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `display.rotate`, `agent.clipboard.*` (LVMP 1.12, ADR 0035): the turned picture and the clipboard, through luzarix-agent.

use std::sync::Arc;

use luz_agent::{Agent, CALL_TIMEOUT};
use luz_control::protocol::types::agent::ClipboardText;
use luz_control::protocol::types::common::Empty;
use luz_control::protocol::types::display::{DisplayInfo, RotateParams};
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_control::server::MethodTable;
use luz_device::display::check_index;
use serde_json::{Value, json};

use super::super::parts::Parts;
use super::{agent_error, invalid};

/// Android passes the clipboard between its processes in one message.
const CLIPBOARD_LIMIT: usize = 262_144;

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_params("display.rotate", move |params: RotateParams| {
        rotate(&device, &params)
    });
    let device = parts.clone();
    table.add_plain("agent.clipboard.get", move || {
        call(&device, "clipboard.get", json!({}))
    });
    let device = parts.clone();
    table.add_params("agent.clipboard.set", move |params: ClipboardText| {
        if params.text.chars().count() > CLIPBOARD_LIMIT {
            let message = format!("the clipboard takes at most {CLIPBOARD_LIMIT} characters");
            return Err(invalid(message));
        }
        call(&device, "clipboard.set", json!({"text": params.text})).map(|_| Empty {})
    });
}

fn call(parts: &Parts, method: &str, params: Value) -> Result<Value, ErrorObject> {
    parts
        .agent
        .call(method, params, CALL_TIMEOUT)
        .map_err(agent_error)
}

fn rotate(parts: &Parts, params: &RotateParams) -> Result<DisplayInfo, ErrorObject> {
    check_index(params.index)?;
    let Some(device) = parts.slot.get() else {
        let message = "the device is still starting";
        return Err(ErrorObject::new(ErrorKind::GuestUnavailable, message));
    };
    let (width, height) = (device.spec.width, device.spec.height);
    let turns = params.rotation.map(|held| held.turns(width, height));
    let answer = call(parts, "display.rotate", json!({"rotation": turns}))?;
    // The events tell the clients (`guest.rs`); the answer may be ahead of them.
    let turned = answer.get("rotation").and_then(Value::as_u64);
    let turned = turned.and_then(|turns| u8::try_from(turns).ok());
    Ok(turned.map_or_else(|| device.display(), |turns| device.display_turned(turns)))
}
