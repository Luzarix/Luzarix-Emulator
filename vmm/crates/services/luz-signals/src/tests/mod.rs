// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the models with state files (cases of `tests/runtime/test_network.py`,
//! `test_places_gnss.py`, `test_battery.py`, `test_netconditions.py`).

mod battery;
mod netconditions;
mod network;
mod places;

use std::path::PathBuf;

/// A fresh, empty folder under the system's temporary folder, removed on drop.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn create(name: &str) -> Scratch {
        let unique = format!(
            "luz-signals-{name}-{}-{}",
            std::process::id(),
            crate::random::os_u64()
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
