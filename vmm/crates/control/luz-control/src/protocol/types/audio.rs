// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `audio.*` (1.12, ADR 0036): how loud the device is on this computer, and what its apps record.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Params of `audio.output.set`: only the given members change. Android's own volume stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AudioOutputParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 100))]
    pub volume: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
}

/// What an app hears when it records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    /// At every start of the device.
    Silence,
    /// The default microphone of the computer, open only while an app records.
    Microphone,
    /// A WAV file.
    File,
}

/// Params of `audio.input.set`. The runtime opens the microphone or the file itself, so this method is for local clients
/// only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AudioInputParams {
    pub source: AudioSource,
    /// With `file` only: the absolute path of a WAV file on the computer that runs the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 32_768))]
    pub path: Option<String>,
    /// With `file` only: from the start again after the end; else silence follows.
    #[serde(default)]
    pub repeat: bool,
}

/// Result of `audio.status`, `audio.output.set` and `audio.input.set`; payload of `audio.changed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AudioStatus {
    /// Android plays something, also while it is muted here.
    pub playing: bool,
    /// An app of the device records.
    pub recording: bool,
    #[schemars(range(max = 100))]
    pub volume: u8,
    pub muted: bool,
    pub input: AudioSource,
    /// The name of the file with the input `file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_file: Option<String>,
}

/// Result of `audio.listen` (ADR 0043): where a program of this computer hears what Android plays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AudioListenInfo {
    /// A pipe that only the user can open; it stays for the life of the device and serves several programs at once.
    pub endpoint: String,
    /// Frames per second: 48000.
    pub rate: u32,
    /// 2: left and right in turn, `i16` little-endian.
    pub channels: u8,
    /// Frames of one block: 480, that is 10 ms.
    pub block_frames: u32,
}
