// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `agent.*`, `vm.time.sync`, `vm.health`, `vm.power_mode.set`: Android itself, through luzarix-agent.

use std::sync::Arc;
use std::time::Duration;

use luz_agent::render::PowerMode;
use luz_agent::{Agent, CALL_TIMEOUT, ui_tree};
use luz_control::protocol::ErrorObject;
use luz_control::protocol::types::agent::{
    AgentHealth, LocaleParams, PropParams, TimezoneParams, UiTreeParams,
};
use luz_control::protocol::types::common::Empty;
use luz_control::protocol::types::package::{PackageParams, PackageReadParams};
use luz_control::protocol::types::vm::TimeSyncResult;
use luz_control::server::MethodTable;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::parts::Parts;
use super::{agent_error, invalid};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PowerModeName {
    #[serde(default)]
    mode: Option<String>,
}

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_plain("agent.health", move || {
        Ok::<_, ErrorObject>(health(&device))
    });
    let device = parts.clone();
    table.add_params("agent.ui.tree", move |params: UiTreeParams| {
        let params = serde_json::to_value(params).map_err(|e| invalid(e.to_string()))?;
        ui_tree::read(
            &*device.agent,
            &params,
            ui_tree::START_LIMIT,
            ui_tree::PAUSE,
        )
        .map_err(agent_error)
    });
    let device = parts.clone();
    table.add_plain("agent.google.id", move || {
        pass(&device, "google.id", &json!({}), CALL_TIMEOUT)
    });
    let device = parts.clone();
    table.add_params("agent.package.files", move |params: PackageParams| {
        pass(&device, "package.files", &params, CALL_TIMEOUT)
    });
    let device = parts.clone();
    table.add_params("agent.package.read", move |params: PackageReadParams| {
        pass(&device, "package.read", &params, CALL_TIMEOUT)
    });
    let device = parts.clone();
    table.add_params("agent.prop.apply", move |params: PropParams| {
        if params.props.is_empty() {
            return Err(invalid("props must be a non-empty object"));
        }
        for (name, value) in &params.props {
            set_property(&device, name, value)?;
        }
        Ok(Empty {})
    });
    let device = parts.clone();
    table.add_params("agent.locale.set", move |params: LocaleParams| {
        set_property(&device, "persist.sys.locale", &params.locale)
    });
    let device = parts.clone();
    table.add_params("agent.timezone.set", move |params: TimezoneParams| {
        let zone = json!({"zone": params.timezone});
        pass(&device, "timezone.set", &zone, CALL_TIMEOUT).map(|_| Empty {})
    });
    add_device(table, parts);
}

fn add_device(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_plain("vm.time.sync", move || {
        let offset = device.clock.sync().map_err(agent_error)?;
        Ok(TimeSyncResult {
            offset_ms_before: offset.unwrap_or(0),
        })
    });
    let device = parts.clone();
    table.add_plain("vm.health", move || {
        Ok::<_, ErrorObject>(device.health.report())
    });
    let device = parts.clone();
    // `mode` null or absent: automatic again (LVMP 1.9, ADR 0022).
    table.add_params("vm.power_mode.set", move |params: PowerModeName| {
        let mode = params.mode.as_deref().map(PowerMode::from_name).transpose();
        let mode = mode.map_err(|error| invalid(error.to_string()))?;
        device.power.render.pin(mode);
        Ok(device.power.status())
    });
}

/// One agent method with the params as they are.
fn pass(
    parts: &Parts,
    method: &str,
    params: &impl Serialize,
    timeout: Duration,
) -> Result<Value, ErrorObject> {
    let params = serde_json::to_value(params).map_err(|e| invalid(e.to_string()))?;
    parts
        .agent
        .call(method, params, timeout)
        .map_err(agent_error)
}

fn set_property(parts: &Parts, name: &str, value: &str) -> Result<Empty, ErrorObject> {
    let params = json!({"name": name, "value": value});
    pass(parts, "prop.set", &params, CALL_TIMEOUT).map(|_| Empty {})
}

fn health(parts: &Parts) -> AgentHealth {
    let connected = parts.agent.is_connected();
    let hello = parts.agent.hello();
    let version = hello.get("version").and_then(Value::as_str);
    AgentHealth {
        connected,
        version: version.filter(|_| connected).map(String::from),
        boot_completed: parts
            .slot
            .get()
            .is_some_and(|device| device.console.booted()),
    }
}
