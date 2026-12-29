// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `lea/1` protocol (`docs/api.md`): envelope, errors, methods, events and the JSON Schema generated from
//! these types (`docs/api.schema.json`).

mod calls;
mod envelope;
mod error;
mod events;
mod schema;

pub use calls::{Call, METHODS};
pub use envelope::{Message, Notification, Outcome, Request, Response};
pub use error::{ErrorData, ErrorKind, ErrorObject};
pub use events::{EVENTS, Event};
pub use luz_control::protocol::{Id, JsonRpcVersion, RequestId};
pub use schema::{api_schema, api_schema_text};

/// API version this crate implements (`major.minor`, `docs/api.md`, "Versioning").
pub const API_VERSION: &str = "1.9";
/// Every version the service speaks, oldest first: a client of an older minor keeps working.
pub const API_VERSIONS: &[&str] = &[
    "1.0", "1.1", "1.2", "1.3", "1.4", "1.5", "1.6", "1.7", "1.8", "1.9",
];
