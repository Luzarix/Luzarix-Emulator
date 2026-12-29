// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Hosts whose sound devices are not written yet (macOS: Core Audio, stage A7).

use super::{Fill, Take};

pub struct Stream;

fn missing() -> String {
    "sound devices of this system are not supported yet".into()
}

impl Stream {
    pub fn play(_rate: u32, _title: &str, _fill: Fill) -> Result<Stream, String> {
        Err(missing())
    }

    pub fn record(_rate: u32, _title: &str, _take: Take) -> Result<Stream, String> {
        Err(missing())
    }

    pub fn runs(&self) -> bool {
        false
    }
}
