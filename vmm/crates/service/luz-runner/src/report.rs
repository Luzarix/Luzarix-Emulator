// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where a supervisor's news goes: the reports of running devices (the API server; a recorder in tests) and the
//! handler told when a device ended on its own for a known cause (the service's restarts, ADR 0021).

use luz_api::types::devices::{
    DeviceBootProgress, DeviceGraphics, DeviceHealth, StateChange, StopCause,
};
use serde_json::Value;

/// Where reports go (the API server; a recorder in tests).
pub trait Reporter: Send + Sync {
    fn state(&self, change: StateChange);
    fn progress(&self, progress: DeviceBootProgress);
    /// A health issue of a running device with its count so far (`device.health`).
    fn health(&self, health: DeviceHealth);
    /// How a starting instance draws, once per start (`device.graphics`, ADR 0018).
    fn graphics(&self, graphics: DeviceGraphics);
    /// Every LVMP event of a running device (`device.subscribe` filters them).
    fn lvmp_event(&self, device: &str, event: &str, params: &Value);
}

/// Told when a device ended on its own for a known cause (ADR 0021): its id, the cause, whether Android had booted
/// and the client that started it.
pub type EndHandler = dyn Fn(&str, StopCause, bool, &str) + Send + Sync;

/// Told when a running device stopped answering (ADR 0046): its id.
pub type FrozenHandler = dyn Fn(&str) + Send + Sync;
