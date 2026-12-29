// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Copying with progress that can be stopped between two pieces.

use std::io::{Read, Write};

const PIECE: usize = 1 << 20;

/// Why a build ended without a layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Somebody asked it to stop.
    Cancelled,
    /// The recipe has refusals.
    Refused(Vec<super::Note>),
    /// The disk, or a file that changed meanwhile.
    Other(String),
}

/// Hears of every piece; [`Failure::Cancelled`] ends the work.
pub trait Steps {
    fn copied(&mut self, bytes: u64) -> Result<(), Failure>;
}

/// Copies `from` into `to`; returns the number of bytes.
pub fn copy(
    from: &mut dyn Read,
    to: &mut dyn Write,
    steps: &mut dyn Steps,
) -> Result<u64, Failure> {
    let other = |e: std::io::Error| Failure::Other(e.to_string());
    let mut buffer = vec![0u8; PIECE];
    let mut total = 0;
    loop {
        steps.copied(0)?;
        let n = from.read(&mut buffer).map_err(other)?;
        if n == 0 {
            return Ok(total);
        }
        to.write_all(&buffer[..n]).map_err(other)?;
        total += n as u64;
        steps.copied(n as u64)?;
    }
}
