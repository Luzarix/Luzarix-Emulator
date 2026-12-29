// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One LVMP session to a device (`docs/lvmp.md`) over the shared JSON-RPC line connection: calls from any
//! thread, events to a handler.

use std::time::Duration;

use luz_api_client::rpc::Connection;
pub use luz_api_client::rpc::{EventHandler, RpcError as CallError};
use serde_json::{Value, json};

/// LVMP versions the service speaks, preferred first.
pub const LVMP_VERSIONS: [&str; 8] = ["1.7", "1.6", "1.5", "1.4", "1.3", "1.2", "1.1", "1.0"];
const CLIENT: &str = concat!("luzd/", env!("CARGO_PKG_VERSION"));

pub struct Lvmp {
    connection: Connection,
    /// Result of `session.hello`.
    pub hello: Value,
}

impl Lvmp {
    /// Opens the device's endpoint and a session that receives `events`.
    pub fn connect(
        endpoint: &str,
        events: &[&str],
        timeout: Duration,
        on_event: EventHandler,
    ) -> Result<Lvmp, CallError> {
        let connection = Connection::open(endpoint, timeout, "luzd", on_event)?;
        let params = json!({ "client": CLIENT, "versions": LVMP_VERSIONS, "events": events });
        let hello = connection.call("session.hello", Some(params), None, timeout)?;
        Ok(Lvmp { connection, hello })
    }

    /// Calls `method` and waits up to `timeout` for its result.
    pub fn call(
        &self,
        method: &str,
        params: Option<Value>,
        request_id: Option<&str>,
        timeout: Duration,
    ) -> Result<Value, CallError> {
        self.connection.call(method, params, request_id, timeout)
    }

    /// Ends the session; the event handler hears the end.
    pub fn close(&self) {
        self.connection.close();
    }
}
