// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Server-side decoding of one incoming message into a `Request`.
//!
//! The envelope is read first, so that a broken message still gets the right JSON-RPC error with the
//! request's `id` and `request_id` whenever they can be read.

use serde::Deserialize;
use serde_json::{Map, Value, error::Category};

use super::calls::{Call, METHODS};
use super::envelope::{Id, JsonRpcVersion, Request, RequestId, Response};
use super::error::{ErrorKind, ErrorObject};

/// Largest accepted message, in bytes (`docs/lvmp.md`, "Transport").
pub const MAX_MESSAGE_BYTES: usize = 4 * 1024 * 1024;

/// Longest accepted `request_id`, in bytes.
const MAX_REQUEST_ID_BYTES: usize = 64;

/// Envelope members, read before the method is known.
#[derive(Deserialize)]
struct RawRequest {
    jsonrpc: Option<String>,
    id: Option<Id>,
    request_id: Option<RequestId>,
    method: Option<String>,
    #[serde(default)]
    params: Option<Value>,
}

/// Decodes one message; on failure returns the error response to send back.
pub fn decode_request(message: &[u8]) -> Result<Request, Box<Response>> {
    if message.len() > MAX_MESSAGE_BYTES {
        let error = ErrorObject::new(ErrorKind::InvalidRequest, "message too large").with_detail(
            format!("{} bytes, limit {MAX_MESSAGE_BYTES}", message.len()),
        );
        return Err(Box::new(Response::failure(None, None, error)));
    }
    let raw: RawRequest = serde_json::from_slice(message).map_err(|e| {
        let kind = match e.classify() {
            Category::Syntax | Category::Eof | Category::Io => ErrorKind::ParseError,
            Category::Data => ErrorKind::InvalidRequest,
        };
        Box::new(Response::failure(
            None,
            None,
            ErrorObject::new(kind, e.to_string()),
        ))
    })?;
    let id = raw.id.clone();
    let request_id = raw.request_id.clone();
    decode_raw(raw).map_err(|error| Box::new(Response::failure(id, request_id, error)))
}

fn decode_raw(raw: RawRequest) -> Result<Request, ErrorObject> {
    let invalid = |message: &str| ErrorObject::new(ErrorKind::InvalidRequest, message);
    if raw.jsonrpc.as_deref() != Some("2.0") {
        return Err(invalid("jsonrpc must be \"2.0\""));
    }
    let id = raw.id.ok_or_else(|| invalid("id is required"))?;
    let request_id = raw
        .request_id
        .ok_or_else(|| invalid("request_id is required"))?;
    if request_id.0.is_empty() || request_id.0.len() > MAX_REQUEST_ID_BYTES {
        return Err(invalid("request_id must have 1 to 64 bytes"));
    }
    let method = raw.method.ok_or_else(|| invalid("method is required"))?;
    let call = decode_call(&method, raw.params)?;
    Ok(Request {
        jsonrpc: JsonRpcVersion::Spec20,
        id,
        request_id,
        call,
    })
}

/// Turns a method name and its params into a typed `Call`.
pub fn decode_call(method: &str, params: Option<Value>) -> Result<Call, ErrorObject> {
    let entry = METHODS
        .iter()
        .find(|entry| entry.name == method)
        .ok_or_else(|| {
            ErrorObject::new(ErrorKind::MethodNotFound, format!("no method {method}"))
        })?;
    // Clients also send `{}` for a method without params (`docs/lvmp.md`).
    let empty = |value: &Value| {
        value.is_null() || (entry.params.is_none() && value.as_object().is_some_and(Map::is_empty))
    };
    let params = params.filter(|value| !empty(value));
    if entry.params.is_none() && params.is_some() {
        return Err(ErrorObject::new(
            ErrorKind::InvalidParams,
            format!("{method} takes no params"),
        ));
    }
    // Absent params are an empty object: a method whose members are all optional takes a call without them.
    let params = params.or_else(|| entry.params.map(|_| Value::Object(Map::new())));
    let mut tagged = Map::new();
    tagged.insert("method".into(), Value::String(method.into()));
    if let Some(params) = params {
        tagged.insert("params".into(), params);
    }
    serde_json::from_value(Value::Object(tagged)).map_err(|e| {
        ErrorObject::new(
            ErrorKind::InvalidParams,
            format!("invalid params of {method}"),
        )
        .with_detail(e.to_string())
    })
}
