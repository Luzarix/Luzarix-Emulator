// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where the service listens (`docs/api.md`, "Transport"): one endpoint per user; over the network (ADR 0031) only when
//! the user switched it on.

/// Largest message on a connection, terminating `\n` excluded (the same limit as LVMP).
pub use luz_control::protocol::MAX_MESSAGE_BYTES;

/// Windows: the named pipe of the service of the user with security identifier `user_sid`
/// (`S-1-5-21-…`); its access list grants that user only and it rejects remote clients.
pub fn pipe_name(user_sid: &str) -> String {
    format!(r"\\.\pipe\luzarix-emulator-{user_sid}")
}

/// macOS: the Unix socket in the user's data folder (`~/Library/Application Support/Luzarix Emulator/`),
/// mode `0600`.
pub const SOCKET_FILE: &str = "luzd.sock";

/// Over the network: the path of the WebSocket (`wss://<address>:<port>/lea/1`), never with a query.
pub const NETWORK_PATH: &str = "/lea/1";

/// Subprotocol a browser offers and the service answers with.
pub const SUBPROTOCOL: &str = "lea.1";

/// Before the token in a second subprotocol: a browser cannot send the `Authorization` header.
pub const TOKEN_SUBPROTOCOL: &str = "lea.token.";

/// How long a client that started the service waits for its endpoint before giving up.
pub const START_WAIT_MS: u64 = 10_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_name_carries_the_user() {
        assert_eq!(
            pipe_name("S-1-5-21-1-2-3-1001"),
            r"\\.\pipe\luzarix-emulator-S-1-5-21-1-2-3-1001"
        );
    }
}
