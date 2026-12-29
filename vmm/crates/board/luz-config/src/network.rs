// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `network` member (`luz-config` 1.1): how the device reaches the internet.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The device's network; absent means Wi-Fi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum NetworkConfig {
    /// A Wi-Fi access point with its own name per device.
    Wifi {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<ProxyUrl>,
        /// 1.4: a proxy of the service's list (`lea/1` `proxies.*`, ADR 0049) instead of `proxy`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy_id: Option<ProxyId>,
    },
    /// A mobile network of a catalog operator: SIM, APN and signal.
    Mobile {
        /// ISO 3166-1 alpha-2 country of the operator.
        #[schemars(regex(pattern = r"^[A-Za-z]{2}$"))]
        country: String,
        /// MCC+MNC of the operator; absent: a random nationwide operator of the country.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(regex(pattern = r"^[0-9]{5,6}$"))]
        operator: Option<String>,
        /// Network generation; absent: the newest the operator offers.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        generation: Option<Generation>,
        /// The SIM's phone number; absent: a number of the operator's country, kept by the device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(regex(pattern = r"^\+?[0-9]{3,15}$"))]
        number: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<ProxyUrl>,
        /// 1.4: a proxy of the service's list (`lea/1` `proxies.*`, ADR 0049) instead of `proxy`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy_id: Option<ProxyId>,
    },
    /// No network at all.
    #[serde(rename = "none")]
    Disconnected,
}

impl NetworkConfig {
    /// The proxy written into the configuration itself.
    pub fn proxy(&self) -> Option<&ProxyUrl> {
        match self {
            NetworkConfig::Wifi { proxy, .. } | NetworkConfig::Mobile { proxy, .. } => {
                proxy.as_ref()
            }
            NetworkConfig::Disconnected => None,
        }
    }

    /// The proxy of the service's list the configuration names.
    pub fn proxy_id(&self) -> Option<&ProxyId> {
        match self {
            NetworkConfig::Wifi { proxy_id, .. } | NetworkConfig::Mobile { proxy_id, .. } => {
                proxy_id.as_ref()
            }
            NetworkConfig::Disconnected => None,
        }
    }
}

/// Mobile network generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Generation {
    #[serde(rename = "2g")]
    G2,
    #[serde(rename = "3g")]
    G3,
    #[serde(rename = "4g")]
    G4,
    #[serde(rename = "5g")]
    G5,
}

/// A proxy of the service's list (UUID).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct ProxyId(
    #[schemars(regex(pattern = r"^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$"))] pub String,
);

/// Upstream proxy for all of the device's traffic:
/// `http://`, `socks4://` or `socks5://`, with optional `user:password@`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct ProxyUrl(
    #[schemars(regex(pattern = r"^(http|socks4|socks5)://([^@/\s]+@)?[^@/\s:]+:[0-9]{1,5}$"))]
    pub String,
);

/// Without the user and the password: debug output ends in logs.
impl fmt::Debug for ProxyUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scheme = self.0.split_once("://").map_or("", |(scheme, _)| scheme);
        let address = self.0.rsplit_once('@').map_or("", |(_, address)| address);
        if address.is_empty() && !self.0.contains('@') {
            return f.debug_tuple("ProxyUrl").field(&self.0).finish();
        }
        f.debug_tuple("ProxyUrl")
            .field(&format!("{scheme}://***@{address}"))
            .finish()
    }
}
