// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `net.*`, `modem.signal.set`, `modem.network.set`: the device's network, its conditions and its upstream proxy.

use std::sync::Arc;

use luz_agent::AgentError;
use luz_control::protocol::types::common::Empty;
use luz_control::protocol::types::net::{MobileStatus, NetStats, NetStatus, NetworkMode};
use luz_control::protocol::types::signals::{
    NetworkGenerationParams, NetworkGenerationResult, SignalParams,
};
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_control::server::MethodTable;
use luz_hal_host::modem::Modem;
use luz_links::{NetError, NetStack, proxy_url};
use luz_signals::netconditions::ConditionsStatus;
use serde_json::{Map, Value};

use super::super::parts::{Parts, lock};
use super::{agent_error, invalid, service_error};

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_plain("net.status", move || Ok::<_, ErrorObject>(status(&device)));
    let device = parts.clone();
    table.add_params("net.proxy.set", move |params: Map<String, Value>| {
        set_proxy(&device, &params)
    });
    let device = parts.clone();
    table.add_plain("net.stats", move || stats(&device));
    let device = parts.clone();
    table.add_params("net.conditions.set", move |params: Map<String, Value>| {
        set_conditions(&device, params)
    });
    let device = parts.clone();
    table.add_plain("net.conditions.status", move || {
        Ok::<_, ErrorObject>(lock(&device.conditions).status())
    });
    let device = parts.clone();
    table.add_params("modem.signal.set", move |params: SignalParams| {
        let set = modem(&device)?.set_signal(f64::from(params.percent));
        set.map(|()| Empty {}).map_err(service_error)
    });
    let device = parts.clone();
    table.add_params(
        "modem.network.set",
        move |params: NetworkGenerationParams| set_generation(&device, &params),
    );
}

/// The mobile network the host controls.
pub fn modem(parts: &Parts) -> Result<&Arc<Modem>, ErrorObject> {
    let message = "the device has no mobile network (network mode is not mobile)";
    parts
        .modem()
        .ok_or_else(|| ErrorObject::new(ErrorKind::NotSupported, message))
}

fn status(parts: &Parts) -> NetStatus {
    let mode = match parts.net.mode.as_str() {
        "wifi" => NetworkMode::Wifi,
        "mobile" => NetworkMode::Mobile,
        _ => NetworkMode::None,
    };
    let mobile = parts.modem().map(|modem| {
        let subscriber = modem.subscriber();
        MobileStatus {
            operator: subscriber.numeric(),
            rat: modem.current_rat(),
            registered: modem.registered(),
            signal_percent: subscriber.signal_percent as f32,
            name: subscriber.long_name,
            country: subscriber.country,
            rats: subscriber.rats,
            number: Some(subscriber.number).filter(|number| !number.is_empty()),
        }
    });
    NetStatus {
        mode,
        ssid: (mode == NetworkMode::Wifi).then(|| parts.net.ssid.clone()),
        mobile,
    }
}

fn stack(parts: &Parts) -> Result<&Arc<NetStack>, ErrorObject> {
    let message = "this device has no own network stack (luz-net is not in the runtime pack)";
    parts
        .stack
        .as_ref()
        .ok_or_else(|| ErrorObject::new(ErrorKind::NotSupported, message))
}

fn stack_error(error: NetError) -> ErrorObject {
    let kind = match error {
        NetError::Refused(_) => ErrorKind::InvalidParams,
        _ => ErrorKind::GuestUnavailable,
    };
    ErrorObject::new(kind, error.to_string())
}

/// The device's upstream proxy from now on (ADR 0024); open connections are closed, nothing goes around it.
fn set_proxy(parts: &Parts, params: &Map<String, Value>) -> Result<Empty, ErrorObject> {
    let url = proxy_url(params.get("upstream")).map_err(|error| invalid(error.to_string()))?;
    stack(parts)?.set_proxy(&url).map_err(stack_error)?;
    Ok(Empty {})
}

fn stats(parts: &Parts) -> Result<NetStats, ErrorObject> {
    let found = stack(parts)?.stats().map_err(stack_error)?;
    Ok(seen_by_device(&found))
}

/// The network stack counts from its own side: what it received is what the device sent.
fn seen_by_device(found: &Value) -> NetStats {
    let count = |name: &str| found.get(name).and_then(Value::as_u64).unwrap_or(0);
    let now = |name: &str| u32::try_from(count(name)).unwrap_or(u32::MAX);
    NetStats {
        rx_bytes: count("tx_bytes"),
        tx_bytes: count("rx_bytes"),
        tcp_connections: now("tcp_connections"),
        udp_flows: now("udp_flows"),
        dns_queries: count("dns_queries"),
    }
}

/// `{preset?, auto?, <values>?}`; the service names what it does not know.
fn set_conditions(
    parts: &Parts,
    mut params: Map<String, Value>,
) -> Result<ConditionsStatus, ErrorObject> {
    let preset = match params.remove("preset") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => Some(name),
        Some(_) => return Err(invalid("preset must be a name")),
    };
    let auto = match params.remove("auto") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(auto)) => Some(auto),
        Some(_) => return Err(invalid("auto must be true or false")),
    };
    // Refused before the choice is kept: nothing would ever apply it.
    if parts.agent.is_absent() {
        return Err(agent_error(AgentError::absent()));
    }
    lock(&parts.conditions)
        .set(preset.as_deref(), auto, params)
        .map_err(service_error)
}

fn set_generation(
    parts: &Parts,
    params: &NetworkGenerationParams,
) -> Result<NetworkGenerationResult, ErrorObject> {
    let asked = serde_json::to_value(params.rat).unwrap_or_default();
    let rat = modem(parts)?
        .set_rat(asked.as_str().unwrap_or_default())
        .map_err(service_error)?;
    let mut conditions = lock(&parts.conditions);
    let auto = conditions.choice.get("auto").and_then(Value::as_bool) == Some(true);
    // The generation is the modem's; the speed that goes with it is the agent's.
    if auto && !parts.agent.is_absent() {
        conditions.apply().map_err(|error| {
            let message = format!("network conditions: {}", error.message);
            ErrorObject::new(ErrorKind::GuestUnavailable, message)
        })?;
    }
    Ok(NetworkGenerationResult { rat })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_download_is_what_the_device_received() {
        let found = json!({ "rx_bytes": 7, "tx_bytes": 9000, "tcp_connections": 1, "dropped": 0 });
        let seen = seen_by_device(&found);
        assert_eq!((seen.rx_bytes, seen.tx_bytes), (9000, 7));
        assert_eq!((seen.tcp_connections, seen.udp_flows), (1, 0));
    }
}
