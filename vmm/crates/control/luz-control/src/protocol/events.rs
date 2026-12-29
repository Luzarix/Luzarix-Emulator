// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! LVMP 1.12 events (`docs/lvmp.md`, "Events"): notifications from `luzvm` to subscribed clients.

use super::types::agent::{AgentHealth, ClipboardChange};
use super::types::audio::AudioStatus;
use super::types::camera::CameraStatus;
use super::types::display::{DisplayInfo, StreamStopped};
use super::types::health::HealthIssue;
use super::types::transfer::TransferProgress;
use super::types::vm::{BootCompleted, BootProgress, GuestPanic, StateChange};
use crate::wire_catalog;

wire_catalog! {
    /// An event: the `method` and `params` members of a notification.
    enum Event, table EVENTS {
        "vm.state_changed" => VmStateChanged(StateChange);
        "vm.boot_completed" => VmBootCompleted(BootCompleted);
        "vm.boot_progress" => VmBootProgress(BootProgress);
        "vm.guest_panic" => VmGuestPanic(GuestPanic);
        "vm.health_issue" => VmHealthIssue(HealthIssue);
        "agent.health_changed" => AgentHealthChanged(AgentHealth);
        "agent.clipboard_changed" => AgentClipboardChanged(ClipboardChange);
        "audio.changed" => AudioChanged(AudioStatus);
        "camera.changed" => CameraChanged(CameraStatus);
        "display.changed" => DisplayChanged(DisplayInfo);
        "display.stream_stopped" => DisplayStreamStopped(StreamStopped);
        "transfer.progress" => TransferProgress(TransferProgress);
    }
}
