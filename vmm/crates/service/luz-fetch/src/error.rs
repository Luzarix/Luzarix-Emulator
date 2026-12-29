// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Why a download failed: the service turns each kind into a lea/1 error (`download`, `cancelled`, `resource`).

use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchErrorKind {
    /// The connection, the address or the source's answer (status, a body cut short).
    Network,
    /// A file whose size or SHA-256 differs from its manifest; the file was deleted.
    Mismatch,
    /// A document without a valid signature of a trusted key.
    Signature,
    /// A catalog or manifest that does not parse or breaks a rule of `docs/packs.md`.
    Format,
    /// The local disk: no room, no access.
    Io,
    /// The caller cancelled.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchError {
    pub kind: FetchErrorKind,
    pub message: String,
    /// The address the failure belongs to.
    pub url: Option<String>,
}

pub type Result<T> = std::result::Result<T, FetchError>;

impl FetchError {
    fn of(kind: FetchErrorKind, url: Option<&str>, message: impl Into<String>) -> FetchError {
        FetchError {
            kind,
            message: message.into(),
            url: url.map(str::to_string),
        }
    }

    pub fn network(url: &str, message: impl Into<String>) -> FetchError {
        Self::of(FetchErrorKind::Network, Some(url), message)
    }

    pub fn mismatch(url: &str, message: impl Into<String>) -> FetchError {
        Self::of(FetchErrorKind::Mismatch, Some(url), message)
    }

    pub fn signature(url: &str, message: impl Into<String>) -> FetchError {
        Self::of(FetchErrorKind::Signature, Some(url), message)
    }

    pub fn format(url: &str, message: impl Into<String>) -> FetchError {
        Self::of(FetchErrorKind::Format, Some(url), message)
    }

    pub fn io(path: &Path, error: impl fmt::Display) -> FetchError {
        Self::of(
            FetchErrorKind::Io,
            None,
            format!("{}: {error}", path.display()),
        )
    }

    pub fn cancelled() -> FetchError {
        Self::of(FetchErrorKind::Cancelled, None, "cancelled")
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.url {
            Some(url) => write!(f, "{} ({url})", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for FetchError {}
