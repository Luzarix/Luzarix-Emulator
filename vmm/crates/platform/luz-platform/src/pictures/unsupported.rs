// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Hosts whose webcams and videos are not read yet (macOS: AVFoundation, stage A7).

use std::path::Path;
use std::time::Duration;

use super::{Picture, Webcam};

pub struct Footage;

fn missing() -> String {
    "webcams, videos and pictures of this system are not supported yet".into()
}

pub fn webcams() -> Result<Vec<Webcam>, String> {
    Err(missing())
}

pub fn still(_path: &Path, _longest: u32) -> Result<Picture, String> {
    Err(missing())
}

impl Footage {
    pub fn webcam(_id: &str, _longest: u32) -> Result<Footage, String> {
        Err(missing())
    }

    pub fn file(_path: &Path, _longest: u32) -> Result<Footage, String> {
        Err(missing())
    }

    pub fn read(&mut self) -> Result<Option<(Duration, Picture)>, String> {
        Err(missing())
    }

    pub fn rewind(&mut self) -> Result<(), String> {
        Err(missing())
    }
}
