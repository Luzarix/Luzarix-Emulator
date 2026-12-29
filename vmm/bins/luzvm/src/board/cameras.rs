// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the device's cameras show (ADR 0038), and its state in the words of LVMP.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use luz_agent::Log;
use luz_camera::{Cameras, Source, Status};
use luz_control::protocol::Event;
use luz_control::protocol::types::camera::{CameraSource, CameraStatus};
use luz_device::spec::DeviceSpec;
use luz_device::vm::CAMERA_GUEST_PORT;

use super::DeviceSlot;

/// The cameras of a device whose image takes their pictures from this computer.
pub fn open(spec: &DeviceSpec, log: &Log, slot: &DeviceSlot) -> Result<Option<Cameras>, String> {
    if !spec.camera {
        return Ok(None);
    }
    let pipe = format!(
        r"\\.\pipe\{}\vsock-connect-{CAMERA_GUEST_PORT}",
        spec.pipe_prefix()
    );
    let device = slot.clone();
    let turns = Arc::new(move || {
        let device = device.get();
        device.map_or(0, |device| device.turns.load(Ordering::Relaxed))
    });
    let slot = slot.clone();
    let changed = Arc::new(move |now: Status| {
        if let Some(device) = slot.get() {
            device.notifier.notify(Event::CameraChanged(status(now)));
        }
    });
    Cameras::start(&pipe, turns, log.clone(), changed)
        .map(Some)
        .map_err(|error| format!("cameras: {error}"))
}

/// A client over the network hears this too: of a file it gets the name, not the path.
pub fn status(now: Status) -> CameraStatus {
    let file = |path: &Path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Some(name.into_owned())
    };
    let (source, name) = match now.source {
        Source::TestPicture => (CameraSource::TestPicture, None),
        Source::Webcam(webcam) => (CameraSource::Webcam, Some(webcam.name)),
        Source::Image(path) => (CameraSource::Image, file(&path)),
        Source::Video { path, .. } => (CameraSource::Video, file(&path)),
    };
    CameraStatus {
        ready: now.ready,
        back: now.back,
        front: now.front,
        source,
        name,
        problem: now.problem,
    }
}
