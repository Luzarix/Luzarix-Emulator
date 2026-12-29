// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `access.*` (1.9, ADR 0031, ADR 0044): who may use the service over the network, and what for. Only for clients on this
//! computer: over the network these methods answer `not_permitted`.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Name of a token: which program or computer it was made for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct TokenName(#[schemars(regex(pattern = r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$"))] pub String);

/// What the clients with a token may do; each level contains the one before it (ADR 0044).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Rights {
    /// See the devices, their states and events, the screen as a stream, statistics.
    View,
    /// And work in them: input, clipboard, position, network conditions, start and stop.
    Control,
    /// And everything else a client over the network may do: create, change, clone, delete, images, layers, downloads.
    Manage,
}

impl Rights {
    /// As the API and the command line write it.
    pub fn name(self) -> &'static str {
        match self {
            Rights::View => "view",
            Rights::Control => "control",
            Rights::Manage => "manage",
        }
    }
}

/// Params of `access.add`. What a token may do is fixed for its life.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenRequest {
    pub name: TokenName,
    /// Absent: `manage`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights: Option<Rights>,
    /// Ids of the devices it is for: no other device exists for its clients. With `view` and `control` only. Absent: every
    /// device, also those made later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 256))]
    pub devices: Option<Vec<String>>,
}

/// Params of the methods that name a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenTarget {
    pub name: TokenName,
}

/// Result of `access.add`. The token is shown here and never again: the service keeps its SHA-256 only.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenAdded {
    pub name: TokenName,
    /// `luz_` and 256 random bits in hex. Whoever has it can do what its level allows.
    #[schemars(regex(pattern = r"^luz_[0-9a-f]{64}$"))]
    pub token: String,
    pub created_at_ms: u64,
    pub rights: Rights,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devices: Option<Vec<String>>,
}

/// Without the token: debug output ends in logs.
impl fmt::Debug for TokenAdded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenAdded")
            .field("name", &self.name)
            .field("created_at_ms", &self.created_at_ms)
            .field("rights", &self.rights)
            .field("devices", &self.devices)
            .finish_non_exhaustive()
    }
}

/// One token, without the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenInfo {
    pub name: TokenName,
    pub created_at_ms: u64,
    /// Absent: what is kept of the token is nothing this service knows, and nobody gets in with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights: Option<Rights>,
    /// Ids of the devices it is for; absent: every device. A deleted device stays in the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devices: Option<Vec<String>>,
    /// When a client last signed in with it; absent: never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at_ms: Option<u64>,
    /// Clients signed in with it now.
    pub connections: u32,
}

/// Params of `access.set_network`: the member `network` of `settings.json` as a whole; what is left out is not set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetworkChoice {
    /// IP address and port to listen on, for example `192.168.1.20:7440`; absent or `null`: the network is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listen: Option<String>,
    /// `true`: TLS on this computer's own address too. Every other address always has it, `false` there is an error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<bool>,
    /// A certificate chain of your own (PEM file); together with `key`. Without it the service makes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Web pages that may connect (`https://panel.example`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origins: Vec<String>,
    /// Names of this computer clients may use besides its addresses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// Host names or addresses `stream.start` may send a screen to for tokens below `manage`, besides the client's own
    /// address (`media.example`, `192.0.2.40`; without a port).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stream_hosts: Vec<String>,
}

/// Whether and how the service listens on the network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetworkAccess {
    /// Address and port it listens on; absent: the network is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listening: Option<String>,
    /// Whether clients connect with TLS (`wss://`), always so beyond this computer.
    pub tls: bool,
    /// With `tls`: the SHA-256 of the certificate (DER) in hex, which a client compares.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[0-9a-f]{64}$"))]
    pub certificate_sha256: Option<String>,
    /// With the service's own certificate: its file (PEM), for clients that trust exactly this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate_file: Option<String>,
    /// Web pages that may connect (`https://panel.example`).
    pub origins: Vec<String>,
    /// Names of this computer clients may use besides its addresses.
    pub hosts: Vec<String>,
    /// Where tokens below `manage` may send a screen, besides the client's own address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stream_hosts: Vec<String>,
    /// Why it does not listen although it was asked to, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// This computer's addresses, for choosing where to listen: those of its wired and wireless network first, then those
    /// of a VPN or a virtual switch. Absent without a network.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub computer_addresses: Vec<ComputerAddress>,
}

/// One address of this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComputerAddress {
    pub address: String,
    /// The connection it belongs to, as the system calls it (`Ethernet`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
}

/// Result of `access.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccessList {
    pub network: NetworkAccess,
    /// By name.
    pub tokens: Vec<TokenInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_has_no_token() {
        let added = TokenAdded {
            name: TokenName("laptop".into()),
            token: "luz_secret".into(),
            created_at_ms: 1,
            rights: Rights::View,
            devices: None,
        };
        let text = format!("{added:?}");
        assert!(
            text.contains("laptop") && !text.contains("secret"),
            "{text}"
        );
    }

    #[test]
    fn levels_contain_the_ones_before() {
        assert!(Rights::View < Rights::Control && Rights::Control < Rights::Manage);
        for rights in [Rights::View, Rights::Control, Rights::Manage] {
            assert_eq!(serde_json::to_value(rights).unwrap(), rights.name());
        }
    }
}
