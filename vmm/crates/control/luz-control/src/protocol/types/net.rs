// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `net.*`: the upstream proxy of the per-device network stack and its counters (ADR 0024; `socks4` 1.10); lvmp 1.1
//! (ADR 0004): the device's network (`net.status`) and its conditions (`net.conditions.*`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Kind of upstream proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProxyKind {
    Http,
    /// 1.10: TCP only, like `http`; the device's UDP is dropped, never sent around the proxy.
    Socks4,
    Socks5,
}

/// One upstream proxy. TCP, UDP (`socks5` only) and DNS of the device go through it, nothing around it (ADR 0024).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Upstream {
    pub kind: ProxyKind,
    #[schemars(length(min = 1, max = 253))]
    pub host: String,
    #[schemars(range(min = 1))]
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Sent only over the local LVMP channel; never logged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// Params of `net.proxy.set`; `upstream: null` means direct connection through the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProxyParams {
    pub upstream: Option<Upstream>,
}

/// Network of the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NetworkMode {
    Wifi,
    Mobile,
    None,
}

/// The mobile network the device is on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MobileStatus {
    /// MCC + MNC.
    #[schemars(length(min = 5, max = 6))]
    pub operator: String,
    /// Network name the phone shows.
    pub name: String,
    /// ISO 3166 alpha-2.
    #[schemars(length(min = 2, max = 2))]
    pub country: String,
    /// Radio technology in use (`gsm`, `umts`, `lte`, `nr`).
    pub rat: String,
    pub rats: Vec<String>,
    pub registered: bool,
    pub signal_percent: f32,
    /// The SIM's phone number (MSISDN, `+` and digits) when the device has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^\+?[0-9]{3,15}$"))]
    pub number: Option<String>,
}

/// Result of `net.status`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetStatus {
    pub mode: NetworkMode,
    /// Wi-Fi name of the device (wifi).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile: Option<MobileStatus>,
}

/// A preset of network conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConditionsPreset {
    /// Follows the mobile network's generation; Wi-Fi as the host's network is.
    Auto,
    Gsm,
    Edge,
    Umts,
    Hspa,
    Lte,
    Nr,
    WifiPoor,
    Offline,
    None,
}

/// Values of network conditions; 0 / absent means not limited.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConditionValues {
    /// Added round trip, ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 10000.0))]
    pub latency_ms: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 5000.0))]
    pub jitter_ms: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 100.0))]
    pub loss_pct: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0))]
    pub down_kbps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0))]
    pub up_kbps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline: Option<bool>,
}

/// Params of `net.conditions.set`: a preset, or values (`auto: true` alone is the `auto` preset).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConditionsParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<ConditionsPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<bool>,
    #[serde(flatten)]
    pub values: ConditionValues,
}

/// Result of `net.conditions.set` and `net.conditions.status`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConditionsStatus {
    /// `auto`, a preset name or `custom`.
    pub choice: String,
    pub auto: bool,
    /// The values in effect.
    pub applied: ConditionValues,
    /// The mobile generation `auto` applied for, if any.
    pub generation: Option<String>,
}

/// Result of `net.stats`: counted at the device's network adapter since its network came up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetStats {
    /// What the device received.
    pub rx_bytes: u64,
    /// What the device sent.
    pub tx_bytes: u64,
    pub tcp_connections: u32,
    pub udp_flows: u32,
    pub dns_queries: u64,
}
