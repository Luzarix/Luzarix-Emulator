// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the services over in-memory streams (no pipes, no VM).

mod battery;

use std::path::PathBuf;

/// A fresh, empty folder under the system's temporary folder, removed on drop.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn create(name: &str) -> Scratch {
        let unique = format!(
            "luz-hal-host-{name}-{}-{}",
            std::process::id(),
            luz_signals::random::os_u64()
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
