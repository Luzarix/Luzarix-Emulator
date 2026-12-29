// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device.*`: control of one running device through its LVMP (`docs/lvmp.md`), which the API does not copy.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::common::DeviceSelector;

/// Params of `device.call`: one LVMP method of a running device. Its params and result are those of
/// `x-lvmp-methods` in `docs/lvmp.schema.json`; LVMP errors come back with their kinds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CallParams {
    pub device: DeviceSelector,
    /// LVMP method (`input.touch`, `display.frames`, `battery.set`); `session.hello` is the service's own.
    #[schemars(regex(pattern = r"^[a-z_]+(\.[a-z_]+)*$"))]
    pub method: String,
    /// LVMP params; absent for methods without params.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// Params of `device.subscribe`: the LVMP events of a device this connection receives as `device.event`.
/// The list replaces the previous one for that device; an empty list ends the subscription. A stopped
/// device keeps the subscription and its events flow again when it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SubscribeParams {
    pub device: DeviceSelector,
    /// LVMP event names (`vm.guest_panic`, `agent.health_changed`).
    pub events: Vec<String>,
}

/// Result of `device.endpoint`: the device's own LVMP endpoint for a client that needs the lowest latency.
/// The client opens it and starts with LVMP `session.hello`; the endpoint lives while the device runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EndpointInfo {
    /// Named pipe (`\\.\pipe\luzarix-vm-<id>`) or Unix socket path.
    pub lvmp: String,
    /// LVMP versions the device's runtime speaks.
    pub lvmp_versions: Vec<String>,
}

/// Payload of `device.event`: one LVMP event of a subscribed device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceEvent {
    /// Device id.
    pub device: String,
    /// LVMP event name.
    pub event: String,
    /// LVMP payload (`x-lvmp-events`).
    pub params: Value,
}
