// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Errors of `lea/1` (`docs/api.md`, "Errors"): the LVMP kinds and codes, plus two of the service.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Stable name of an error; clients branch on it, never on `message`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The message is not valid JSON.
    ParseError,
    /// Valid JSON, but not a valid request envelope, or the first request is not `session.hello`.
    InvalidRequest,
    /// No such method in this service (see `session.hello`).
    MethodNotFound,
    /// The params do not match the method schema or break a rule outside it (name, labels, config).
    InvalidParams,
    /// A bug in `luzd`; its log has the details.
    InternalError,
    /// The device's state does not allow the method (`devices.update` of a running device's config).
    VmState,
    /// The host or the image lacks what the method needs.
    NotSupported,
    /// Another operation holds the device or the image; retry later.
    Busy,
    /// No such device or image.
    NotFound,
    /// Passed through from a device's LVMP: its agent is not connected.
    GuestUnavailable,
    /// The operation did not finish in time.
    Timeout,
    /// The host lacks disk space, memory or handles.
    Resource,
    /// Versions do not match (API version, image and runtime).
    Incompatible,
    /// The name is taken, or the image is used by devices.
    Conflict,
    /// The device was created by another client: repeat with `force`.
    ForceRequired,
    /// 1.8: a download failed — the network, the source's answer, a digest or signature that does not match
    /// (`detail` names the address; ADR 0028).
    Download,
    /// 1.8: the operation was cancelled (`pull.cancel`; 1.9: `images.prepare_cancel`, `layers.build_cancel`).
    Cancelled,
    /// 1.9: not for a client over the network, or not with its token (`detail` names the method; ADR 0031, ADR 0044).
    NotPermitted,
}

impl ErrorKind {
    /// JSON-RPC `code` of this kind; LVMP kinds keep their LVMP codes.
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
            Self::Conflict => -32009,
            Self::ForceRequired => -32010,
            Self::Download => -32011,
            Self::Cancelled => -32012,
            Self::NotPermitted => -32013,
        }
    }

    /// Whether the same request may succeed when sent again unchanged.
    pub fn retryable(self) -> bool {
        matches!(
            self,
            Self::Busy | Self::Timeout | Self::GuestUnavailable | Self::Download
        )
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

/// Details of an error.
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

    /// The same error with a machine-oriented detail (member path, the other client's name).
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.data.detail = Some(detail.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lvmp_kinds_keep_their_codes() {
        use luz_control::protocol::ErrorKind as Lvmp;
        let pairs = [
            (ErrorKind::ParseError, Lvmp::ParseError),
            (ErrorKind::InvalidParams, Lvmp::InvalidParams),
            (ErrorKind::VmState, Lvmp::VmState),
            (ErrorKind::GuestUnavailable, Lvmp::GuestUnavailable),
            (ErrorKind::Incompatible, Lvmp::Incompatible),
        ];
        for (api, lvmp) in pairs {
            assert_eq!(api.code(), lvmp.code());
            assert_eq!(api.retryable(), lvmp.retryable());
        }
    }
}
