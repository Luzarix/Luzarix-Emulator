// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `display.*`: geometry, rotation, video stream, direct-output window and screenshots.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How the picture is held: `portrait` and `landscape` say what they mean on every panel, `*_reversed` is upside down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    Portrait,
    Landscape,
    PortraitReversed,
    LandscapeReversed,
}

impl Rotation {
    /// In the order Android turns a panel that is higher than wide; a wide one starts at `landscape`.
    const TURNS: [Rotation; 4] = [
        Rotation::Portrait,
        Rotation::Landscape,
        Rotation::PortraitReversed,
        Rotation::LandscapeReversed,
    ];

    /// The orientation after `turns` quarter turns of the picture on a panel of this size.
    pub fn of_panel(width: u32, height: u32, turns: u8) -> Rotation {
        Self::TURNS[(usize::from(turns) + usize::from(width > height)) % 4]
    }

    /// The quarter turns (0–3, Android's `Display.getRotation()`) that give this orientation on a panel of this size.
    pub fn turns(self, width: u32, height: u32) -> u8 {
        (self as u8 + 4 - u8::from(width > height)) % 4
    }
}

/// One display as the guest sees it. Frames and touches are always the panel's (`width` × `height`), however the picture
/// on it is turned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DisplayInfo {
    pub index: u8,
    pub width: u32,
    pub height: u32,
    pub dpi: u16,
    pub refresh_hz: u16,
    pub rotation: Rotation,
    /// Quarter turns clockwise (1.12) by which Android turned the picture on the panel: a client that turns it back by as
    /// many shows it upright.
    #[serde(default)]
    #[schemars(range(max = 3))]
    pub turns: u8,
}

/// Result of `display.info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DisplayList {
    pub displays: Vec<DisplayInfo>,
}

/// Params of `display.configure`: only the given members change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DisplayConfig {
    #[serde(default)]
    #[schemars(range(max = 3))]
    pub index: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 320, max = 7680))]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 320, max = 7680))]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 120, max = 640))]
    pub dpi: Option<u16>,
    /// 30, 60, 90 or 120.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 30, max = 120))]
    pub refresh_hz: Option<u16>,
}

/// Params of `display.rotate`: turns the picture and keeps it so. The result says how it is turned then: an app that fixes
/// its orientation, as most home screens do, keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RotateParams {
    #[serde(default)]
    #[schemars(range(max = 3))]
    pub index: u8,
    /// `null` or absent (1.12): as the device's sensors say again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Rotation>,
}

/// Video codec of a display stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    H264,
}

/// Params of `display.stream.start`: encoded frames go to a local endpoint the client listens on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StreamStartParams {
    #[serde(default)]
    #[schemars(range(max = 3))]
    pub index: u8,
    pub codec: Codec,
    /// Named pipe (`\\.\pipe\...`) or Unix socket path; frame framing: `docs/lvmp.md`, "Streams".
    #[schemars(length(min = 1, max = 260))]
    pub endpoint: String,
    #[schemars(range(min = 1, max = 120))]
    pub max_fps: u16,
    #[schemars(range(min = 100, max = 50_000))]
    pub bitrate_kbps: u32,
}

/// Names a running stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StreamId {
    #[schemars(length(min = 1, max = 64))]
    pub stream_id: String,
}

/// Payload of the `display.stream_stopped` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StreamStopped {
    pub stream_id: String,
    pub reason: String,
}

/// Protocol of a display's frame ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum FrameProtocol {
    /// `docs/frames.md`, major 1.
    #[serde(rename = "lfr/1")]
    Lfr1,
}

/// Result of `display.frames` (1.3, ADR 0006): the shared-memory ring the display's frames are
/// published to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FrameRingInfo {
    pub index: u8,
    pub protocol: FrameProtocol,
    /// Name of the ring's mapping (Windows: `Local\luzarix-frames-<uuid>-<index>`).
    #[schemars(length(min = 1, max = 260))]
    pub name: String,
    pub width: u32,
    pub height: u32,
}

/// Params of `display.screenshot`: the PNG is written to `path` on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotParams {
    #[serde(default)]
    #[schemars(range(max = 3))]
    pub index: u8,
    #[schemars(length(min = 1, max = 32767))]
    pub path: String,
}

/// Result of `display.screenshot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotResult {
    pub path: String,
    pub width: u32,
    pub height: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_orientation_means_the_same_on_a_high_and_a_wide_panel() {
        let phone = [0, 1, 2, 3].map(|turns| Rotation::of_panel(720, 1280, turns));
        assert_eq!(phone, Rotation::TURNS);
        assert_eq!(Rotation::of_panel(2560, 1600, 0), Rotation::Landscape);
        assert_eq!(Rotation::of_panel(2560, 1600, 3), Rotation::Portrait);
        for (width, height) in [(720, 1280), (2560, 1600)] {
            for turns in 0..4 {
                let rotation = Rotation::of_panel(width, height, turns);
                assert_eq!(rotation.turns(width, height), turns);
            }
        }
    }
}
