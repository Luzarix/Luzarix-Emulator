// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Client of the device control protocol LVMP (`docs/lvmp.md` of the emulator): JSON-RPC 2.0, one message per
//! line, over the device's own endpoint, which the service names (`device.endpoint`).

mod client;

pub use client::{Client, LvmpError};

/// Versions this client speaks, newest first; `display.frames` needs 1.3, `vm.boot_progress` 1.4.
pub const VERSIONS: [&str; 6] = ["1.12", "1.4", "1.3", "1.2", "1.1", "1.0"];
