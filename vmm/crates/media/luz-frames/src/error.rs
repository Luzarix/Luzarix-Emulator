// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Errors of the frame ring.

use std::fmt;
use std::io;

use crate::layout::MAX_CONSUMERS;

#[derive(Debug)]
pub enum FrameError {
    /// The mapping or an event could not be created or opened.
    Open(io::Error),
    /// The mapping is not a ring this crate understands, or the data does not fit it.
    Layout(String),
    /// All consumer entries are taken by running processes.
    NoConsumerEntry,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Open(error) => write!(f, "frame ring unavailable: {error}"),
            FrameError::Layout(message) => write!(f, "frame ring layout: {message}"),
            FrameError::NoConsumerEntry => write!(
                f,
                "the device's screen already has {MAX_CONSUMERS} readers (streams and windows): stop a stream or close one"
            ),
        }
    }
}

impl std::error::Error for FrameError {}
