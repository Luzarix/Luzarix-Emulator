// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! LVMP errors (`docs/lvmp.md`, "Errors"): JSON-RPC codes plus LVMP codes in -32001..-32099.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Stable name of an error; clients branch on it, never on `message`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The message is not valid JSON.
    ParseError,
    /// Valid JSON, but not a valid request envelope.
    InvalidRequest,
    /// No such method in this server (see `session.hello`).
    MethodNotFound,
    /// The params do not match the method schema.
    InvalidParams,
    /// A bug in `luzvm`; the diagnostic bundle has the details.
    InternalError,
    /// The VM is in a state that does not allow the method (`vm.resume` while running).
    VmState,
    /// The board or the host lacks what the method needs.
    NotSupported,
    /// Another operation holds the resource; retry later.
    Busy,
    /// A named object (snapshot, stream) does not exist.
    NotFound,
    /// The method needs `luzarix-agent`, and it is not connected.
    GuestUnavailable,
    /// The operation did not finish in time.
    Timeout,
    /// The host lacks disk space, memory or handles.
    Resource,
    /// Versions do not match (LVMP version, snapshot format, image and board).
    Incompatible,
}

impl ErrorKind {
    /// JSON-RPC `code` of this kind.
    pub fn code(self) -> i32 {
        match self {
            Self::ParseError => -32700,
            Self::InvalidRequest => -32600,
            Self::MethodNotFound => -32601,
            Self::InvalidParams => -32602,
            Self::InternalError => -32603,
            Self::VmState => -32001,
            Self::NotSupported => -32002,
            Self::Busy => -32003,
            Self::NotFound => -32004,
            Self::GuestUnavailable => -32005,
            Self::Timeout => -32006,
            Self::Resource => -32007,
            Self::Incompatible => -32008,
        }
    }

    /// Whether the same request may succeed when sent again unchanged.
    pub fn retryable(self) -> bool {
        matches!(self, Self::Busy | Self::Timeout | Self::GuestUnavailable)
    }
}

/// The `error` member of a failed response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ErrorObject {
    pub code: i32,
    /// Human-readable, English; may change between versions.
    pub message: String,
    pub data: ErrorData,
}

/// LVMP details of an error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ErrorData {
    pub kind: ErrorKind,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl ErrorObject {
    /// An error of `kind` with a human-readable `message`.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            code: kind.code(),
            message: message.into(),
            data: ErrorData {
                kind,
                retryable: kind.retryable(),
                detail: None,
            },
        }
    }

    /// The same error with a machine-oriented detail (field path, measured value).
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.data.detail = Some(detail.into());
        self
    }
}
