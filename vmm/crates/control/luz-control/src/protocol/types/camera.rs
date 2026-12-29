// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `camera.*` (1.12, ADR 0038): what the device's back and front camera show.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CameraSource {
    /// A moving picture the device draws itself; at every start of the device.
    TestPicture,
    /// A webcam of the computer, on only while an app of the device uses a camera.
    Webcam,
    /// A still picture, shown whole.
    Image,
    /// A video without its sound, from its start each time an app opens a camera.
    Video,
}

/// Params of `camera.source.set`. The runtime opens the webcam or the file itself, so this method is for local clients
/// only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CameraSourceParams {
    pub source: CameraSource,
    /// With `webcam` only: its `id` of `camera.webcams`; the first one when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 1024))]
    pub webcam: Option<String>,
    /// With `image` and `video` only: the absolute path of a file on the computer that runs the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 32_768))]
    pub path: Option<String>,
    /// With `video` only: from the start again after the end; else its last picture stays.
    #[serde(default)]
    pub repeat: bool,
}

/// Result of `camera.status` and `camera.source.set`; payload of `camera.changed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CameraStatus {
    /// The device's cameras are connected; they are a while before `vm.boot_completed`.
    pub ready: bool,
    /// An app uses the back camera.
    pub back: bool,
    /// An app uses the front camera.
    pub front: bool,
    pub source: CameraSource,
    /// The name of the webcam or of the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Why the source shows nothing now: the webcam is taken by another program, or was pulled out. It is tried again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A webcam of the computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Webcam {
    /// Stays the same while it is plugged into the same port.
    pub id: String,
    /// As the system shows it.
    pub name: String,
}

/// Result of `camera.webcams`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Webcams {
    pub webcams: Vec<Webcam>,
}
