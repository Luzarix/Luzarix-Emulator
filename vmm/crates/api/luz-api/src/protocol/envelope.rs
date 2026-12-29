// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! JSON-RPC 2.0 envelope of `lea/1` (`docs/api.md`, "Envelope"): the LVMP envelope with an optional
//! `request_id`.

use luz_control::protocol::{Id, JsonRpcVersion, RequestId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::calls::Call;
use super::error::ErrorObject;
use super::events::Event;

/// A method call from a client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Request {
    pub jsonrpc: JsonRpcVersion,
    pub id: Id,
    /// Correlation id of one operation across the client, `luzd`, LVMP and their logs. With it a retry is
    /// answered once: the service keeps the responses of the last 256 request ids for 10 minutes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<RequestId>,
    #[serde(flatten)]
    pub call: Call,
}

/// The answer to one request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Response {
    pub jsonrpc: JsonRpcVersion,
    /// Id of the request; `null` only when the request could not be parsed.
    pub id: Option<Id>,
    /// Echo of the request's `request_id`, when it had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<RequestId>,
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// Either the `result` or the `error` member of a response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Method result; its schema is named by `x-lea-methods` in `docs/api.schema.json`.
    Result(Value),
    Error(ErrorObject),
}

/// An event from the service; it has no id and gets no answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Notification {
    pub jsonrpc: JsonRpcVersion,
    #[serde(flatten)]
    pub event: Event,
}

/// Any message on a `lea/1` connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
// One message at a time lives here: a box would save nothing.
#[allow(clippy::large_enum_variant)]
pub enum Message {
    Request(Box<Request>),
    Response(Response),
    Notification(Box<Notification>),
}

impl Response {
    /// A successful response to `request` carrying `result`.
    pub fn success(request: &Request, result: Value) -> Self {
        Self {
            jsonrpc: JsonRpcVersion::Spec20,
            id: Some(request.id.clone()),
            request_id: request.request_id.clone(),
            outcome: Outcome::Result(result),
        }
    }

    /// A failed response; `id` is `None` when the request could not be read.
    pub fn failure(id: Option<Id>, request_id: Option<RequestId>, error: ErrorObject) -> Self {
        Self {
            jsonrpc: JsonRpcVersion::Spec20,
            id,
            request_id,
            outcome: Outcome::Error(error),
        }
    }
}
