// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The manager as a client of the `luzd` service (ADR 0010, `docs/api.md`): calls, the event stream that keeps
//! the windows live, and the shapes the interface already knows.

pub mod device_events;
pub mod events;
pub mod network;
pub mod views;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use luz_api_client::{Client, RpcError};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{AppError, AppResult, ErrorKind};

/// Name and version the manager gives in `session.hello`; the service records it as creator / starter.
pub const CLIENT: &str = concat!("luzarix-manager/", env!("CARGO_PKG_VERSION"));
/// The client name alone, as devices carry it.
pub const CLIENT_NAME: &str = "luzarix-manager";
const TEST_CONNECT: Duration = Duration::from_secs(5);

/// Connects to the service as the manager (`events`: what to listen to), starting it when it does not run. It is not
/// started on a computer without the Visual C++ runtime: it would not run there (`prerequisites`).
pub fn connect(events: &[&str]) -> Result<Client, RpcError> {
    if let Some(reason) = crate::prerequisites::blocks_service() {
        return Err(RpcError::transport(reason));
    }
    // Development only: `LUZD_ENDPOINT` names a service that already runs (the one `luzd` reads), so that a test
    // leaves the user's service alone.
    if cfg!(debug_assertions)
        && let Ok(endpoint) = std::env::var("LUZD_ENDPOINT")
    {
        return Client::connect_to(&endpoint, CLIENT, events, TEST_CONNECT);
    }
    Client::connect(CLIENT, events)
}

/// One connection for calls, opened on first use and opened again after the service went away. Calls of several threads go
/// on side by side: a slow one (`devices.stop`, the first `host.check`) holds no other.
#[derive(Default)]
pub struct ServiceLink {
    client: Mutex<Option<Arc<Client>>>,
}

impl ServiceLink {
    /// Calls `method`; a connection that ended is replaced once (the service exits when quiet and is started
    /// again on demand).
    pub fn call(&self, method: &str, params: Option<Value>) -> AppResult<Value> {
        self.request(method, params).map_err(app_error)
    }

    /// As `call`, with the service's own error: for a caller that branches on its kind.
    pub fn request(&self, method: &str, params: Option<Value>) -> Result<Value, RpcError> {
        let client = self.client()?;
        match client.call(method, params.clone()) {
            Err(error) if error.kind == "transport" => {
                self.forget(&client);
                self.client()?.call(method, params)
            }
            other => other,
        }
    }

    /// Calls `method` and reads its result as `T`.
    pub fn call_as<T: DeserializeOwned>(
        &self,
        method: &str,
        params: Option<Value>,
    ) -> AppResult<T> {
        let value = self.call(method, params)?;
        serde_json::from_value(value)
            .map_err(|error| AppError::runtime(format!("{method}: {error}")))
    }

    /// Whether the connected service has `method` (`session.hello`); `false` before the first call.
    pub fn offers(&self, method: &str) -> bool {
        self.client.lock().is_ok_and(|slot| {
            slot.as_ref()
                .is_some_and(|client| lists(&client.hello, method))
        })
    }

    /// The connection, locked only while it is opened: whoever calls meanwhile waits for the same one.
    fn client(&self) -> Result<Arc<Client>, RpcError> {
        let mut slot = self
            .client
            .lock()
            .map_err(|_| RpcError::transport("lock"))?;
        match slot.as_ref() {
            Some(client) => Ok(client.clone()),
            None => Ok(slot.insert(Arc::new(connect(&[])?)).clone()),
        }
    }

    /// Drops the connection that `ended`, unless another call has replaced it already.
    fn forget(&self, ended: &Arc<Client>) {
        if let Ok(mut slot) = self.client.lock() {
            slot.take_if(|client| Arc::ptr_eq(client, ended));
        }
    }
}

/// A service error as the interface shows it, with the place the service names.
pub fn app_error(error: RpcError) -> AppError {
    let detail = error
        .error
        .as_ref()
        .and_then(|e| e["data"]["detail"].as_str())
        .map(str::to_string);
    AppError { detail, ..shown(error) }
}

fn shown(error: RpcError) -> AppError {
    let kind = match error.kind.as_str() {
        "not_found" => ErrorKind::NotFound,
        "vm_state" | "busy" => ErrorKind::State,
        "invalid_params" | "conflict" => ErrorKind::Invalid,
        "force_required" => {
            let owner = error
                .error
                .as_ref()
                .and_then(|e| e["data"]["detail"].as_str())
                .unwrap_or("another program");
            return AppError::state(format!("This device belongs to {owner}"));
        }
        "transport" => {
            return AppError::runtime(format!(
                "The emulator service is not reachable: {}",
                error.message
            ));
        }
        "guest_unavailable" | "timeout" => ErrorKind::Control,
        _ => ErrorKind::Runtime,
    };
    AppError::new(kind, capitalized(&error.message))
}

fn capitalized(message: &str) -> String {
    let mut chars = message.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Whether the result of `session.hello` names `method`.
fn lists(hello: &Value, method: &str) -> bool {
    hello["methods"]
        .as_array()
        .is_some_and(|methods| methods.iter().any(|name| name == method))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_older_service_does_not_offer_prepared_disks() {
        let older = json!({ "methods": ["images.list", "images.import"] });
        assert!(!lists(&older, "images.prepare"));
        let current = json!({ "methods": ["images.list", "images.prepare"] });
        assert!(lists(&current, "images.prepare"));
        assert!(!lists(&json!({}), "images.prepare"));
    }

    #[test]
    fn the_place_the_service_names_is_kept() {
        let refused = |detail: Value| RpcError {
            kind: "not_found".into(),
            message: "no such proxy".into(),
            error: Some(json!({ "data": { "kind": "not_found", "detail": detail } })),
        };
        let error = app_error(refused(json!("config.network.proxy_id")));
        assert_eq!(error.detail.as_deref(), Some("config.network.proxy_id"));
        assert_eq!((error.kind, error.message.as_str()), (ErrorKind::NotFound, "No such proxy"));
        assert_eq!(app_error(refused(Value::Null)).detail, None);
        assert_eq!(app_error(RpcError::transport("gone")).detail, None);
    }
}
