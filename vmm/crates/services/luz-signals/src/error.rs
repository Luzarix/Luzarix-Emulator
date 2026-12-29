// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Errors of the services, by the LVMP error kind the caller answers with.

use std::fmt;

/// What went wrong, named after the LVMP error kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The request's parameters are wrong (`invalid_params`).
    InvalidParams,
    /// This device cannot do it (`not_supported`).
    NotSupported,
    /// Not in the device's current state (`vm_state`).
    VmState,
    /// Something else is in the way (`busy`).
    Busy,
    /// The thing named does not exist (`not_found`).
    NotFound,
    /// The guest does not answer (`guest_unavailable`).
    GuestUnavailable,
    /// A state file could not be read or written (`internal`).
    Io,
}

impl ErrorKind {
    /// The LVMP name of the kind.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::InvalidParams => "invalid_params",
            ErrorKind::NotSupported => "not_supported",
            ErrorKind::VmState => "vm_state",
            ErrorKind::Busy => "busy",
            ErrorKind::NotFound => "not_found",
            ErrorKind::GuestUnavailable => "guest_unavailable",
            ErrorKind::Io => "internal",
        }
    }
}

/// An error with its kind and a message for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Error {
        Error {
            kind,
            message: message.into(),
        }
    }

    /// `invalid_params`.
    pub fn invalid(message: impl Into<String>) -> Error {
        Error::new(ErrorKind::InvalidParams, message)
    }

    /// `vm_state`.
    pub fn state(message: impl Into<String>) -> Error {
        Error::new(ErrorKind::VmState, message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.as_str(), self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Error {
        Error::new(ErrorKind::Io, error.to_string())
    }
}
