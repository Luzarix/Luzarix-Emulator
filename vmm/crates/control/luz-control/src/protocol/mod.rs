// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! LVMP protocol (`docs/lvmp.md`): envelope, errors, methods, events, decoding and the JSON Schema
//! generated from these types (`docs/lvmp.schema.json`).

mod calls;
mod catalog;
mod decode;
mod envelope;
mod error;
mod events;
mod schema;
pub mod types;

pub use calls::{Call, METHODS};
pub use catalog::{CatalogEntry, SchemaFn};
pub use decode::{MAX_MESSAGE_BYTES, decode_call, decode_request};
pub use envelope::{
    Id, JsonRpcVersion, Message, Notification, Outcome, Request, RequestId, Response,
};
pub use error::{ErrorData, ErrorKind, ErrorObject};
pub use events::{EVENTS, Event};
pub use schema::{lvmp_schema, lvmp_schema_text};

/// LVMP version this crate implements (`major.minor`, `docs/lvmp.md`, "Versioning").
pub const LVMP_VERSION: &str = "1.12";
