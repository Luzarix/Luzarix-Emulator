// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `network.operators` (1.8): the mobile operators a device's SIM can be of (`luz-config` `network.operator`).

use luz_config::network::Generation;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Params of `network.operators`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OperatorParams {
    /// Only this country (ISO 3166 alpha-2, `DE`); absent: every country of the catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[A-Za-z]{2}$"))]
    pub country: Option<String>,
}

/// Result of `network.operators`: countries by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OperatorList {
    pub countries: Vec<OperatorCountry>,
}

/// One country and the public networks a device without a named operator gets one of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OperatorCountry {
    /// ISO 3166 alpha-2: `luz-config` `network.country`.
    pub country: String,
    pub name: String,
    pub operators: Vec<OperatorInfo>,
}

/// One operator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OperatorInfo {
    /// MCC + MNC (`26201`): `luz-config` `network.operator`.
    pub numeric: String,
    /// The name the device shows.
    pub name: String,
    /// What the network runs, oldest first: `luz-config` `network.generation`.
    pub technologies: Vec<Generation>,
}
