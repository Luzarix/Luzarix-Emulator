// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The list of proxies the service keeps (`proxies.*`, ADR 0049). Passwords and rotation links pass through here on
//! their way in; nothing here logs or keeps them, and the service never gives them back.

use std::time::Duration;

use luz_api::types::proxies::{
    ImportProxiesParams, ImportedProxies, ProxyCheck, ProxyInfo, ProxyList, UpdateProxyParams,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::service::{app_error, connect};
use crate::state::AppState;

/// A changed proxy is handed to every running device that uses it before the service answers.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(60);
/// 20 s of the check itself, after those of other clients that wait for their turn.
const CHECK_TIMEOUT: Duration = Duration::from_secs(90);
/// The provider's link takes up to 30 s, then the proxy has to come back and is checked.
const ROTATE_TIMEOUT: Duration = Duration::from_secs(180);

/// `None` with a service older than the list.
#[tauri::command(async)]
pub fn proxies_list(state: State<'_, AppState>) -> AppResult<Option<Vec<ProxyInfo>>> {
    // The first call of the connection: only then it is known what the service offers.
    state.service.call("service.info", None)?;
    if !state.service.offers("proxies.list") {
        return Ok(None);
    }
    let list: ProxyList = state.service.call_as("proxies.list", None)?;
    Ok(Some(list.proxies))
}

#[tauri::command(async)]
pub fn proxies_add(url: String) -> AppResult<ProxyInfo> {
    call("proxies.add", json!({ "url": url }), CHANGE_TIMEOUT)
}

#[tauri::command(async)]
pub fn proxies_import(lines: ImportProxiesParams) -> AppResult<ImportedProxies> {
    call("proxies.import", lines, CHANGE_TIMEOUT)
}

/// What the change leaves out stays.
#[tauri::command(async)]
pub fn proxies_update(change: UpdateProxyParams) -> AppResult<ProxyInfo> {
    call("proxies.update", change, CHANGE_TIMEOUT)
}

/// `detach`: also when stopped devices use it; they connect directly from then on.
#[tauri::command(async)]
pub fn proxies_delete(proxy: String, detach: bool) -> AppResult<()> {
    let params = json!({ "proxy": proxy, "detach": detach });
    call::<Value>("proxies.delete", params, CHANGE_TIMEOUT).map(|_| ())
}

/// `service` tells the exit address; without one the service of this computer chooses.
#[tauri::command(async)]
pub fn proxies_check(proxy: String, service: Option<String>) -> AppResult<ProxyCheck> {
    call("proxies.check", asked("proxy", proxy, service), CHECK_TIMEOUT)
}

/// A proxy that is not in the list; nothing is kept.
#[tauri::command(async)]
pub fn proxies_check_url(url: String, service: Option<String>) -> AppResult<ProxyCheck> {
    call("proxies.check", asked("url", url, service), CHECK_TIMEOUT)
}

/// A new exit address by the proxy's rotation link, and a check of it.
#[tauri::command(async)]
pub fn proxies_rotate(proxy: String, service: Option<String>) -> AppResult<ProxyCheck> {
    call("proxies.rotate", asked("proxy", proxy, service), ROTATE_TIMEOUT)
}

/// The params of a check. Without a `service` they are what a service older than the choice knows.
fn asked(what: &str, which: String, service: Option<String>) -> Value {
    let mut params = json!({ what: which });
    if let Some(service) = service {
        params["service"] = service.into();
    }
    params
}

/// On a connection of its own: eight checks go on at a time, and the shared one would hold up every other call.
fn call<T: DeserializeOwned>(method: &str, params: impl Serialize, timeout: Duration) -> AppResult<T> {
    let params = serde_json::to_value(params)
        .map_err(|error| AppError::runtime(format!("{method}: {error}")))?;
    let result = connect(&[])
        .and_then(|client| client.call_with_timeout(method, Some(params), timeout))
        .map_err(app_error)?;
    serde_json::from_value(result).map_err(|error| AppError::runtime(format!("{method}: {error}")))
}

#[cfg(test)]
mod tests {
    use luz_api::types::proxies::CheckProxyParams;

    use super::*;

    const ID: &str = "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35";

    /// What the interface leaves out must not reach the service as a member: it would take the name or the link away.
    #[test]
    fn a_change_names_only_what_differs() {
        let sent = json!({ "proxy": ID, "name": "", "url": "http://192.0.2.1:80" });
        let change: UpdateProxyParams = serde_json::from_value(sent.clone()).unwrap();
        assert_eq!(serde_json::to_value(change).unwrap(), sent);
    }

    #[test]
    fn a_check_names_a_service_only_when_one_is_chosen() {
        let url = "http://192.0.2.1:80";
        let plain = asked("url", url.into(), None);
        assert_eq!(plain, json!({ "url": url }));
        let chosen = asked("proxy", ID.into(), Some("https://ip.example/".into()));
        assert_eq!(
            chosen,
            json!({ "proxy": ID, "service": "https://ip.example/" })
        );
        for params in [plain, chosen] {
            let known: CheckProxyParams = serde_json::from_value(params.clone()).unwrap();
            assert_eq!(serde_json::to_value(known).unwrap(), params);
        }
    }

    /// The list and the checks answer with what the service said: nothing of it is dropped on the way to the page.
    #[test]
    fn everything_a_check_found_reaches_the_interface() {
        let found = json!({ "ok": true, "checked_at_ms": 5, "latency_ms": 48, "exit_ip": "198.51.100.7", "country": "FI",
            "city": "Helsinki", "time_zone": "Europe/Helsinki", "location": { "latitude": 60.2, "longitude": 24.9 },
            "network": "AS64500 Example Networks", "system": "linux", "exit_lasts_s": 600, "udp": true });
        let check: ProxyCheck = serde_json::from_value(found.clone()).unwrap();
        assert_eq!(serde_json::to_value(check).unwrap(), found);
    }

    #[test]
    fn the_kinds_of_the_interface_are_those_of_the_service() {
        for kind in ["http", "socks5", "socks4"] {
            let sent = json!({ "text": "192.0.2.1:1080", "kind": kind });
            let lines: ImportProxiesParams = serde_json::from_value(sent.clone()).unwrap();
            assert_eq!(serde_json::to_value(lines).unwrap(), sent);
        }
    }
}
