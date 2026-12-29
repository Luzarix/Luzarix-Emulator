// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `network` of `luz-config` in the interface's shape (`Network` of `src/shared/lib/ipc.ts`) and back.

use luz_config::network::{NetworkConfig, ProxyUrl};
use serde_json::{Value, json};

/// `{mode, country, operator, generation, proxy_id, proxy}`; `proxy` without its user and password: the cards show it.
pub fn network_view(network: Option<&NetworkConfig>) -> Value {
    let mut view = match network {
        None | Some(NetworkConfig::Wifi { .. }) => json!({ "mode": "wifi" }),
        Some(NetworkConfig::Disconnected) => json!({ "mode": "none" }),
        Some(NetworkConfig::Mobile {
            country,
            operator,
            generation,
            ..
        }) => json!({
            "mode": "mobile",
            "country": country,
            "operator": operator.clone().unwrap_or_default(),
            "generation": generation
                .map(|g| serde_json::to_value(g).unwrap_or(Value::Null))
                .unwrap_or(json!("4g")),
        }),
    };
    if let Some(id) = network.and_then(NetworkConfig::proxy_id) {
        view["proxy_id"] = json!(id);
    }
    if let Some(url) = network.and_then(NetworkConfig::proxy) {
        view["proxy"] = json!(without_user(url));
    }
    view
}

fn without_user(ProxyUrl(url): &ProxyUrl) -> String {
    match (url.split_once("://"), url.rsplit_once('@')) {
        (Some((scheme, _)), Some((_, address))) => format!("{scheme}://{address}"),
        _ => url.clone(),
    }
}

/// The interface's network choice as `luz-config` `network`.
pub fn network_config(network: &Value) -> Value {
    let (mut out, members): (Value, &[&str]) = match network["mode"].as_str() {
        Some("mobile") => (
            json!({ "mode": "mobile", "country": network["country"] }),
            &["operator", "generation", "proxy_id"],
        ),
        Some("none") => (json!({ "mode": "none" }), &[]),
        _ => (json!({ "mode": "wifi" }), &["proxy_id"]),
    };
    for key in members {
        if network[key].as_str().is_some_and(|value| !value.is_empty()) {
            out[key] = network[key].clone();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35";

    fn view(config: Value) -> Value {
        network_view(Some(&serde_json::from_value(config).unwrap()))
    }

    #[test]
    fn a_proxy_of_the_list_goes_there_and_back() {
        let wifi = json!({ "mode": "wifi", "proxy_id": ID });
        assert_eq!(network_config(&wifi), wifi);
        assert_eq!(view(wifi.clone()), wifi);
        let mobile = json!({ "mode": "mobile", "country": "DE", "operator": "", "generation": "5g", "proxy_id": ID });
        let config = network_config(&mobile);
        assert_eq!(config, json!({ "mode": "mobile", "country": "DE", "generation": "5g", "proxy_id": ID }));
        assert_eq!(view(config), mobile);
    }

    #[test]
    fn a_direct_or_absent_network_has_no_proxy() {
        assert_eq!(network_view(None), json!({ "mode": "wifi" }));
        assert_eq!(network_config(&json!({ "mode": "wifi", "proxy_id": "" })), json!({ "mode": "wifi" }));
        let offline = json!({ "mode": "none", "proxy_id": ID });
        assert_eq!(network_config(&offline), json!({ "mode": "none" }));
    }

    #[test]
    fn an_address_of_its_own_is_shown_without_its_user() {
        for (url, shown) in [
            ("socks5://me:secret@192.0.2.1:1080", "socks5://192.0.2.1:1080"),
            ("http://192.0.2.1:8080", "http://192.0.2.1:8080"),
        ] {
            assert_eq!(view(json!({ "mode": "wifi", "proxy": url }))["proxy"], shown);
        }
    }
}
