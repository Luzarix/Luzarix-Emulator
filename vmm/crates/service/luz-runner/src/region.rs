// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The time zone of a device and its first place (ADR 0053): those of where it goes online from.

use luz_api::types::proxies::ProxyCheck;
use luz_config::config::DeviceConfig;
use luz_config::network::NetworkConfig;
use serde_json::{Value, json};

/// The runtime takes the time zone of this computer.
const COMPUTER: &str = "computer";

/// `time_zone` of `device.json`: an IANA name, `computer`, or none, and Android keeps what it has: a mobile network tells
/// it the time zone, and nobody knows that of a proxy that was not checked. This computer's would tell where its user is.
pub(crate) fn time_zone(config: &DeviceConfig, exit: Option<&ProxyCheck>) -> Option<String> {
    if config.time_zone.is_some() {
        return config.time_zone.clone();
    }
    match &config.network {
        Some(NetworkConfig::Mobile { .. }) => None,
        Some(network) if network.proxy().is_some() || network.proxy_id().is_some() => {
            exit?.time_zone.clone()
        }
        _ => Some(COMPUTER.into()),
    }
}

/// `place` of `device.json`: near it a new device is, unless its SIM card names a country.
pub(crate) fn place(config: &DeviceConfig, exit: Option<&ProxyCheck>) -> Value {
    let mobile = matches!(config.network, Some(NetworkConfig::Mobile { .. }));
    let location = exit.and_then(|exit| exit.location).filter(|_| !mobile);
    json!(location)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(members: &str) -> DeviceConfig {
        let text = format!(
            r#"{{"luz_config":"1.4","profile":"testing","image":{{"id":"img"}}{members}}}"#
        );
        serde_json::from_str(&text).unwrap()
    }

    fn exit() -> ProxyCheck {
        let exit = json!({ "ok": true, "checked_at_ms": 1, "udp": true, "time_zone": "Europe/Amsterdam",
            "location": { "latitude": 52.3, "longitude": 4.9 } });
        serde_json::from_value(exit).unwrap()
    }

    #[test]
    fn the_time_zone_is_that_of_the_way_to_the_internet() {
        let proxy =
            r#","network":{"mode":"wifi","proxy_id":"6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35"}"#;
        let own = r#","network":{"mode":"wifi","proxy":"http://h:1"}"#;
        let mobile = r#","network":{"mode":"mobile","country":"DE","proxy":"http://h:1"}"#;
        let chosen = r#","time_zone":"Asia/Tokyo""#;
        let zone = |members: &str, exit: Option<&ProxyCheck>| time_zone(&config(members), exit);
        assert_eq!(zone("", None).as_deref(), Some(COMPUTER));
        assert_eq!(
            zone(proxy, Some(&exit())).as_deref(),
            Some("Europe/Amsterdam")
        );
        assert_eq!(zone(proxy, None), None, "a proxy nobody checked");
        assert_eq!(zone(own, None), None);
        assert_eq!(zone(mobile, Some(&exit())), None, "the network tells it");
        for members in ["", proxy, mobile] {
            let members = format!("{chosen}{members}");
            assert_eq!(zone(&members, Some(&exit())).as_deref(), Some("Asia/Tokyo"));
        }
        assert_eq!(place(&config(proxy), Some(&exit()))["latitude"], 52.3);
        assert!(place(&config(mobile), Some(&exit())).is_null());
        assert!(place(&config(""), None).is_null());
    }
}
