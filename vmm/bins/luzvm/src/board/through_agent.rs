// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The services that work through luzarix-agent: its session and the ones that call it (network conditions, health,
//! render rate).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use luz_agent::health::HealthWatcher;
use luz_agent::render::{DisplayRates, PowerMode, RenderRate, setting_params};
use luz_agent::{AGENT_PORT, Agent, AgentClient, AgentError, AgentErrorKind, AgentKey};
use luz_agent::{Log as LogFn, PipeConnector};
use luz_control::protocol::Event;
use luz_control::protocol::types::agent::AgentHealth;
use luz_device::spec::DeviceSpec;
use luz_hal_host::modem::Modem;
use luz_signals::netconditions::NetConditions;
use luz_signals::network::Network;
use luz_signals::{Error, ErrorKind};
use serde_json::Value;

use super::DeviceSlot;
use super::parts::TOMBSTONES;
use super::viewers::Viewers;

/// An agent error as the services report it.
fn service_error(error: AgentError) -> Error {
    let kind = match error.kind {
        AgentErrorKind::InvalidParams => ErrorKind::InvalidParams,
        AgentErrorKind::GuestUnavailable => ErrorKind::GuestUnavailable,
        AgentErrorKind::NotSupported => ErrorKind::NotSupported,
        _ => ErrorKind::Io,
    };
    Error::new(kind, error.message)
}

pub fn agent(
    spec: &DeviceSpec,
    key: &AgentKey,
    log: &LogFn,
    slot: &DeviceSlot,
) -> Arc<AgentClient> {
    let (log, slot) = (log.clone(), slot.clone());
    let changed = move |connected: bool, hello: &Value| {
        let version = hello.get("version").and_then(Value::as_str);
        let state = if connected {
            "connected"
        } else {
            "disconnected"
        };
        log(format!("agent {state} {}", version.unwrap_or("")).trim());
        if let Some(device) = slot.get() {
            device
                .notifier
                .notify(Event::AgentHealthChanged(AgentHealth {
                    connected,
                    version: version.map(String::from),
                    boot_completed: device.console.booted(),
                }));
        }
    };
    let connector = PipeConnector::vsock(&spec.pipe_prefix(), AGENT_PORT);
    let client = AgentClient::new(Box::new(connector), key.clone(), Box::new(changed));
    Arc::new(client.absent(!spec.agent))
}

pub fn conditions(
    spec: &DeviceSpec,
    net: &Network,
    modem: Option<Arc<Modem>>,
    agent: &Arc<AgentClient>,
    log: &LogFn,
) -> Arc<Mutex<NetConditions>> {
    let (agent, log) = (agent.clone(), log.clone());
    Arc::new(Mutex::new(NetConditions::new(
        &spec.device_dir,
        &net.mode,
        net.other.get("conditions"),
        Box::new(move |values| {
            let params = Value::Object(values.clone());
            agent
                .call("net.conditions", params, Duration::from_secs(30))
                .map_err(service_error)
        }),
        Box::new(move || modem.as_ref().map(|modem| modem.current_rat())),
        Box::new(move |line| log(line)),
    )))
}

pub fn health(
    spec: &DeviceSpec,
    agent: &Arc<AgentClient>,
    log: &LogFn,
    slot: &DeviceSlot,
) -> HealthWatcher {
    let slot = slot.clone();
    let notify = move |issue: Value| {
        if let (Some(device), Ok(issue)) = (slot.get(), serde_json::from_value(issue)) {
            device.notifier.notify(Event::VmHealthIssue(issue));
        }
    };
    HealthWatcher::new(
        agent.clone(),
        spec.file(TOMBSTONES),
        Arc::new(notify),
        log.clone(),
    )
}

/// Who watches the device's display.
pub fn viewers(spec: &DeviceSpec) -> Viewers {
    Viewers::new(format!("{}-0", spec.frame_ring()))
}

/// The render rate follows who watches (ADR 0022): Android's cap through the agent.
pub fn render(
    spec: &DeviceSpec,
    agent: &Arc<AgentClient>,
    log: &LogFn,
) -> Result<Arc<RenderRate>, String> {
    let floor = PowerMode::from_name(&spec.power_mode).map_err(|e| e.to_string())?;
    let viewers = viewers(spec);
    let agent = agent.clone();
    let apply = move |hz: u32| {
        agent
            .call("settings.put", setting_params(hz), Duration::from_secs(10))
            .map(|_| ())
    };
    Ok(Arc::new(RenderRate::new(
        Box::new(move || viewers.pids()),
        floor,
        Box::new(apply),
        log.clone(),
        DisplayRates::of(spec.refresh_hz),
    )))
}
