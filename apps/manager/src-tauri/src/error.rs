// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Errors of the manager's commands: a kind the interface branches on and a message it shows.

use std::fmt;
use std::io;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// Bad input from the interface (a name, a profile value).
    Invalid,
    /// No such device or image.
    NotFound,
    /// The device is not in a state that allows the action.
    State,
    /// The service or what runs the devices is missing or failed.
    Runtime,
    /// The device's control channel (LVMP) failed or refused.
    Control,
    /// Files and folders.
    Io,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppError {
    pub kind: ErrorKind,
    pub message: String,
    /// The place the service names (`data.detail`): a member of a configuration, or what stands in the way.
    pub detail: Option<String>,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> AppError {
        AppError { kind, message: message.into(), detail: None }
    }

    pub fn invalid(message: impl Into<String>) -> AppError {
        AppError::new(ErrorKind::Invalid, message)
    }

    pub fn not_found(message: impl Into<String>) -> AppError {
        AppError::new(ErrorKind::NotFound, message)
    }

    pub fn state(message: impl Into<String>) -> AppError {
        AppError::new(ErrorKind::State, message)
    }

    pub fn runtime(message: impl Into<String>) -> AppError {
        AppError::new(ErrorKind::Runtime, message)
    }

    pub fn control(message: impl Into<String>) -> AppError {
        AppError::new(ErrorKind::Control, message)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AppError {}

impl From<io::Error> for AppError {
    fn from(error: io::Error) -> AppError {
        AppError::new(ErrorKind::Io, error.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> AppError {
        AppError::new(ErrorKind::Io, format!("bad JSON: {error}"))
    }
}
