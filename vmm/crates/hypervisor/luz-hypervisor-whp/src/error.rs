// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Failure of a WHP or memory call, with the HRESULT the readiness check explains.

use std::fmt;

/// A failed Windows call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WhpError {
    /// The API that failed (`WHvCreatePartition`).
    pub call: &'static str,
    /// HRESULT, or the Win32 error for memory calls.
    pub code: i32,
}

impl WhpError {
    pub(crate) fn check(call: &'static str, hresult: i32) -> Result<(), Self> {
        if hresult < 0 {
            Err(Self {
                call,
                code: hresult,
            })
        } else {
            Ok(())
        }
    }

    /// HRESULT as the hex text the readiness report shows (`0xC0350005`).
    pub fn code_text(&self) -> String {
        format!("0x{:08X}", self.code as u32)
    }
}

impl fmt::Display for WhpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} failed with {}", self.call, self.code_text())
    }
}

impl std::error::Error for WhpError {}
