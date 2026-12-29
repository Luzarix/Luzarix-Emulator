// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `input.touch`, `input.key`, `input.text`, `input.gamepad`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use luz_agent::screen::SLEEP_KEYS;
use luz_agent::{Agent, AgentErrorKind};
use luz_control::protocol::types::common::Empty;
use luz_control::protocol::types::input::{
    GamepadParams, KeyAction, KeyParams, TextParams, TouchAction, TouchParams,
};
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_control::server::MethodTable;
use luz_links::{Contact, linux_key, untypeable};
use serde_json::json;

use super::super::parts::{Parts, lock};
use super::invalid;

const LONGEST_TEXT: usize = 65_536;
/// How many characters of a refused text the error names.
const NAMED_CHARACTERS: usize = 64;

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_params("input.touch", move |params: TouchParams| {
        touch(&device, &params)
    });
    let device = parts.clone();
    table.add_params("input.key", move |params: KeyParams| key(&device, &params));
    let device = parts.clone();
    table.add_params("input.text", move |params: TextParams| {
        text(&device, &params.text)
    });
    let device = parts.clone();
    table.add_params("input.gamepad", move |params: GamepadParams| {
        gamepad(&device, &params)
    });
    let device = parts.clone();
    table.add_development("dev.input_counters", move || {
        let pipe = &device.touch.device;
        Ok(json!({"touch_sent": pipe.sent(), "touch_failed": pipe.failed()}))
    });
}

fn touch(parts: &Parts, params: &TouchParams) -> Result<Empty, ErrorObject> {
    if params.events.is_empty() {
        return Err(invalid("events must be a non-empty list"));
    }
    // Held for the whole call: the events of two clients do not mix within one.
    let mut contacts = lock(&parts.contacts);
    for event in &params.events {
        let pointer = event.pointer;
        if event.action == TouchAction::Down {
            contacts.last_id += 1;
            let id = contacts.last_id;
            contacts.down.insert(pointer, id);
        }
        let Some(tracking) = contacts.down.get(&pointer).copied() else {
            return Err(invalid(format!("pointer {pointer} is not down")));
        };
        let pressure = f64::from(event.pressure.unwrap_or(1.0));
        if !(0.0..=1.0).contains(&pressure) {
            return Err(invalid("pressure must be 0.0-1.0"));
        }
        let place = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
        let (slot, x, y) = (i32::from(pointer), place(event.x), place(event.y));
        let lifted = matches!(event.action, TouchAction::Up | TouchAction::Cancel);
        let tracking = if lifted { -1 } else { tracking };
        parts
            .touch
            .frame(&[Contact::new(slot, tracking, x, y, pressure)]);
        if lifted {
            contacts.down.remove(&pointer);
        }
    }
    Ok(Empty {})
}

fn key(parts: &Parts, params: &KeyParams) -> Result<Empty, ErrorObject> {
    let refused = |message: String| Err(ErrorObject::new(ErrorKind::NotSupported, message));
    if parts.keep_screen_on && SLEEP_KEYS.contains(&params.key.as_str()) {
        return refused("the screen of this device is kept on".into());
    }
    let Some(code) = linux_key(&params.key) else {
        return refused(format!(
            "key {} is not on the board keyboard map",
            params.key
        ));
    };
    match params.action {
        KeyAction::Press => parts.keyboard.key(code, false),
        KeyAction::Down => {
            parts.keyboard.down(code);
        }
        KeyAction::Up => {
            parts.keyboard.up(code);
        }
    }
    Ok(Empty {})
}

fn gamepad(parts: &Parts, params: &GamepadParams) -> Result<Empty, ErrorObject> {
    let Some(gamepad) = &parts.gamepad else {
        let message = "this device has no gamepad: `devices.gamepad` is off, or its runtime pack cannot give it one";
        return Err(ErrorObject::new(ErrorKind::NotSupported, message));
    };
    gamepad
        .set(&params.buttons, &params.axes, Instant::now())
        .map_err(|unknown| invalid(unknown.to_string()))?;
    Ok(Empty {})
}

/// Text of any language through the agent and the board's input method; an image without them gets US-layout keys,
/// which type ASCII only.
fn text(parts: &Parts, text: &str) -> Result<Empty, ErrorObject> {
    if text.is_empty() || text.chars().count() > LONGEST_TEXT {
        return Err(invalid("text: 1-65536 characters"));
    }
    let typed = parts
        .agent
        .call("input.text", json!({"text": text}), Duration::from_secs(10));
    let Err(error) = typed else {
        return Ok(Empty {});
    };
    match error.kind {
        AgentErrorKind::VmState => {
            return Err(ErrorObject::new(
                ErrorKind::VmState,
                "no text field has the focus",
            ));
        }
        AgentErrorKind::NotSupported
        | AgentErrorKind::Unavailable
        | AgentErrorKind::GuestUnavailable => {}
        _ => return Err(ErrorObject::new(ErrorKind::InternalError, error.message)),
    }
    let missed = untypeable(text);
    if !missed.is_empty() {
        let message = "this image has no input method for these characters";
        let named: String = missed.chars().take(NAMED_CHARACTERS).collect();
        return Err(ErrorObject::new(ErrorKind::NotSupported, message).with_detail(named));
    }
    parts.keyboard.type_text(text);
    Ok(Empty {})
}
