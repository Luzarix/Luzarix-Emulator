// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Errors of agent calls: the kinds the agent answers with (`luzarix-agent/1`) and the host's own.

use std::fmt;

/// The kind of a failed agent call. The agent's kinds pass through to LVMP; a kind this host does not know
/// stays as text in [`AgentErrorKind::Other`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentErrorKind {
    /// The host has no session with the agent, or the session ended during the call.
    GuestUnavailable,
    /// The agent of this image has no such method (an older image).
    NotSupported,
    /// The guest's state does not allow it (no text field has the focus).
    VmState,
    /// The agent refused the params.
    InvalidParams,
    /// The named object does not exist in the guest.
    NotFound,
    /// The agent's service the method needs is not available yet.
    Unavailable,
    /// The agent failed; also the kind of an error without one.
    InternalError,
    /// Any other kind the agent sent.
    Other(String),
}

impl AgentErrorKind {
    /// The kind as the agent writes it.
    pub fn as_str(&self) -> &str {
        match self {
            Self::GuestUnavailable => "guest_unavailable",
            Self::NotSupported => "not_supported",
            Self::VmState => "vm_state",
            Self::InvalidParams => "invalid_params",
            Self::NotFound => "not_found",
            Self::Unavailable => "unavailable",
            Self::InternalError => "internal_error",
            Self::Other(kind) => kind,
        }
    }

    /// The kind of the agent's text.
    pub fn from_wire(kind: &str) -> AgentErrorKind {
        match kind {
            "guest_unavailable" => Self::GuestUnavailable,
            "not_supported" => Self::NotSupported,
            "vm_state" => Self::VmState,
            "invalid_params" => Self::InvalidParams,
            "not_found" => Self::NotFound,
            "unavailable" => Self::Unavailable,
            "internal_error" => Self::InternalError,
            other => Self::Other(other.to_string()),
        }
    }
}

/// A failed agent call: its kind and the agent's (or the host's) message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentError {
    pub kind: AgentErrorKind,
    pub message: String,
}

/// The image has no agent, so nothing that needs one will ever work on this device (ADR 0047).
const ABSENT: &str = "this device's image has no Luzarix agent, which this needs";

impl AgentError {
    /// There is no agent in the image: known before any call.
    pub fn absent() -> AgentError {
        AgentError::new(AgentErrorKind::NotSupported, ABSENT)
    }

    /// Whether the agent is missing, not only one of its methods.
    pub fn is_absent(&self) -> bool {
        self.kind == AgentErrorKind::NotSupported && self.message == ABSENT
    }

    pub fn new(kind: AgentErrorKind, message: impl Into<String>) -> AgentError {
        AgentError {
            kind,
            message: message.into(),
        }
    }

    /// No session with the agent.
    pub fn unavailable(message: impl Into<String>) -> AgentError {
        AgentError::new(AgentErrorKind::GuestUnavailable, message)
    }
}

/// The message alone, as the runtime logs it.
impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AgentError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_keep_their_text() {
        for text in [
            "guest_unavailable",
            "not_supported",
            "vm_state",
            "invalid_params",
            "not_found",
            "unavailable",
            "internal_error",
            "busy",
        ] {
            assert_eq!(AgentErrorKind::from_wire(text).as_str(), text);
        }
        assert_eq!(AgentError::unavailable("gone").to_string(), "gone");
        assert!(AgentError::absent().is_absent());
        assert!(!AgentError::new(AgentErrorKind::NotSupported, "no").is_absent());
    }
}
