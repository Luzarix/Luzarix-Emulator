// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! JSON-RPC 2.0 envelope of LVMP messages (`docs/lvmp.md`, "Envelope").

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::calls::Call;
use super::error::ErrorObject;
use super::events::Event;

/// The `jsonrpc` member: always `"2.0"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum JsonRpcVersion {
    #[default]
    #[serde(rename = "2.0")]
    Spec20,
}

/// JSON-RPC request id, unique among the pending requests of one connection.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Id {
    Number(u64),
    Text(String),
}

/// Correlation id of one operation across the engine, `luzvm` and their logs.
/// A retry of the same operation reuses it, and the server answers it only once.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct RequestId(#[schemars(length(min = 1, max = 64))] pub String);

/// A method call from the client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Request {
    pub jsonrpc: JsonRpcVersion,
    pub id: Id,
    pub request_id: RequestId,
    #[serde(flatten)]
    pub call: Call,
}

/// The answer to one request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Response {
    pub jsonrpc: JsonRpcVersion,
    /// Id of the request; `null` only when the request could not be parsed.
    pub id: Option<Id>,
    /// Echo of the request's `request_id`, when it could be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<RequestId>,
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// Either the `result` or the `error` member of a response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Method result; its schema is named by `x-lvmp-methods` in `docs/lvmp.schema.json`.
    Result(Value),
    Error(ErrorObject),
}

/// An event from the server; it has no id and gets no answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Notification {
    pub jsonrpc: JsonRpcVersion,
    #[serde(flatten)]
    pub event: Event,
}

/// Any message on an LVMP connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Message {
    Request(Request),
    Response(Response),
    Notification(Notification),
}

impl Response {
    /// A successful response to `request` carrying `result`.
    pub fn success(request: &Request, result: Value) -> Self {
        Self {
            jsonrpc: JsonRpcVersion::Spec20,
            id: Some(request.id.clone()),
            request_id: Some(request.request_id.clone()),
            outcome: Outcome::Result(result),
        }
    }

    /// A failed response; `id` and `request_id` are `None` when the request could not be read.
    pub fn failure(id: Option<Id>, request_id: Option<RequestId>, error: ErrorObject) -> Self {
        Self {
            jsonrpc: JsonRpcVersion::Spec20,
            id,
            request_id,
            outcome: Outcome::Error(error),
        }
    }
}
