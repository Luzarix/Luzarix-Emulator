// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `proxies.*` (1.9, ADR 0049): the list of proxies devices can use (`luz-config` `network.proxy_id`). Passwords and
//! rotation links go in and never come out.

use luz_config::network::{ProxyId, ProxyUrl};
use luz_control::protocol::types::net::ProxyKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The name of a proxy, for people; two may have the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct ProxyName(
    #[schemars(regex(
        pattern = r"^[^\s\x00-\x1f\x7f](?:[^\x00-\x1f\x7f]{0,62}[^\s\x00-\x1f\x7f])?$"
    ))]
    pub String,
);

/// A link that makes the proxy change its exit address (mobile proxies): called with `GET`, not through the proxy.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct RotateUrl(
    #[schemars(regex(pattern = r"^https?://[^\s\x00-\x1f\x7f]{1,2000}$"))]
    pub String,
);

/// Without the link: it holds the key to the provider, and debug output ends in logs.
impl std::fmt::Debug for RotateUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RotateUrl(..)")
    }
}

/// A service that answers with the address of its caller: as text, in the lines of Cloudflare's trace or as an object with
/// the member `ip`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct CheckService(
    #[schemars(regex(pattern = r"^https://[^\s\x00-\x1f\x7f]{1,500}$"))]
    pub String,
);

/// Where an exit address is, as far as the maps of addresses know.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExitLocation {
    #[schemars(range(min = -90, max = 90))]
    pub latitude: f64,
    #[schemars(range(min = -180, max = 180))]
    pub longitude: f64,
}

/// JSON has no number that is none, so a location equals itself.
impl Eq for ExitLocation {}

/// The family of a system, told by the order of the options in its TCP handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExitSystem {
    /// Linux, and so Android.
    Linux,
    Windows,
    /// macOS and iOS.
    Apple,
}

/// One proxy of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProxyInfo {
    pub id: ProxyId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<ProxyName>,
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    pub has_password: bool,
    /// It has a rotation link: `proxies.rotate` works.
    pub can_rotate: bool,
    /// Ids of the devices whose configuration names it.
    pub devices: Vec<String>,
    /// The last check of this address; absent: not checked since it was added or changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_check: Option<ProxyCheck>,
    /// Why no device can use it, for people: its password was sealed by another user or on another computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// What a check found. A proxy that does not work is a result, not an error of the call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProxyCheck {
    /// A device would reach the internet through it.
    pub ok: bool,
    pub checked_at_ms: u64,
    /// Until a connection through the proxy is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u32>,
    /// The address the internet sees; absent although `ok`: it could not be learnt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_ip: Option<String>,
    /// ISO 3166-1 alpha-2 country of `exit_ip`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[A-Z]{2}$"))]
    pub country: Option<String>,
    /// City of `exit_ip`, in English. This and what follows is known as far as services told it (ADR 0052).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    /// IANA time zone of `exit_ip`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    /// The middle of that city.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<ExitLocation>,
    /// Number and name of the network `exit_ip` belongs to: `AS64500 Example Networks`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    /// The system sites see: that of the computer or phone the proxy leaves by, not that of the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<ExitSystem>,
    /// The shortest time, in seconds, after which checks saw the proxy leave by another address without having been asked
    /// to; 0: each connection has another one. Absent: no such change was seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_lasts_s: Option<u32>,
    /// It carries UDP (`socks5` only): QUIC and calls of apps work. Without it their UDP is dropped, never sent around.
    pub udp: bool,
    /// Why it failed, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Result of `proxies.list`, in the order they were added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProxyList {
    pub proxies: Vec<ProxyInfo>,
}

/// Params of `proxies.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddProxyParams {
    pub url: ProxyUrl,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<ProxyName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate_url: Option<RotateUrl>,
}

/// Params of `proxies.import`: one proxy per line, as `kind://[user:password@]host:port`, `host:port`,
/// `host:port:user:password` or `user:password@host:port`. Empty lines and lines that begin with `#` are left out.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportProxiesParams {
    #[schemars(length(min = 1, max = 1_048_576))]
    pub text: String,
    /// Kind of the lines that name none; absent: `http`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ProxyKind>,
}

/// Without the lines: they hold passwords, and debug output ends in logs.
impl std::fmt::Debug for ImportProxiesParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportProxiesParams")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// Result of `proxies.import`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportedProxies {
    pub added: Vec<ProxyInfo>,
    /// The other lines, by number.
    pub skipped: Vec<SkippedLine>,
}

/// A line that gave no new proxy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkippedLine {
    /// From 1.
    pub line: u32,
    /// For people; never the line itself.
    pub reason: String,
    /// The same proxy of the list, its password included, when that is the reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listed: Option<ProxyId>,
}

/// Params of `proxies.update`; what is absent stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProxyParams {
    pub proxy: ProxyId,
    /// Address and user. Without a password in it the stored one stays, as long as host and user name are the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<ProxyUrl>,
    /// An empty text takes the name away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub name: Option<String>,
    /// An empty text takes the link away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 2008))]
    pub rotate_url: Option<String>,
}

/// Params of `proxies.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteProxyParams {
    pub proxy: ProxyId,
    /// Also when stopped devices use it: from then on they connect directly.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub detach: bool,
}

/// Params of `proxies.check`: exactly one of `proxy` and `url`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckProxyParams {
    /// One of the list; the result is kept as its `last_check`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<ProxyId>,
    /// One that is not in the list; nothing is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<ProxyUrl>,
    /// Tells the exit address, and by that whether the proxy works; absent: Cloudflare, or Google when it is not reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<CheckService>,
}

/// Params of `proxies.rotate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RotateProxyParams {
    pub proxy: ProxyId,
    /// As in `proxies.check`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<CheckService>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_has_no_secret() {
        let link = RotateUrl("https://provider.example/rotate?key=secret".into());
        let lines = ImportProxiesParams {
            text: "192.0.2.1:1080:user:secret".into(),
            kind: Some(ProxyKind::Socks5),
        };
        let url = ProxyUrl("socks5://user:secret@192.0.2.1:1080".into());
        let text = format!("{link:?} {lines:?} {url:?}");
        assert!(
            text.contains("Socks5") && !text.contains("secret"),
            "{text}"
        );
    }
}
