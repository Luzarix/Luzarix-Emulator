// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `stream.*` (1.6; `latency` 1.7; `sound`, `codec` 1.9): a device's screen, and its sound, sent to a WHIP server (ADR 0023,
//! 0043, 0048, `docs/stream.md`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::types::common::DeviceSelector;

/// How a picture is encoded (1.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodec {
    /// H.264 Main: every player knows it.
    H264,
    /// HEVC Main.
    Hevc,
    /// AV1 Main.
    Av1,
}

/// The codec `stream.start` asks for (1.9).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CodecChoice {
    /// Without a word: every player shows it.
    #[default]
    H264,
    /// The offer lists AV1 and HEVC, where this computer encodes them in hardware, then H.264; the server's answer decides.
    Auto,
    Hevc,
    Av1,
}

impl CodecChoice {
    /// The one that is named; `None` with `auto`.
    pub fn named(self) -> Option<VideoCodec> {
        match self {
            CodecChoice::Auto => None,
            CodecChoice::H264 => Some(VideoCodec::H264),
            CodecChoice::Hevc => Some(VideoCodec::Hevc),
            CodecChoice::Av1 => Some(VideoCodec::Av1),
        }
    }

    fn is_h264(&self) -> bool {
        *self == CodecChoice::H264
    }
}

/// Params of `stream.start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartParams {
    pub device: DeviceSelector,
    /// The WHIP endpoint the offer is posted to (`http://…` or `https://…`). With a token below `manage` (1.9) its host is
    /// the client's own address or one of `network.stream_hosts`.
    #[schemars(length(min = 8, max = 2048), regex(pattern = r"^https?://"))]
    pub url: String,
    /// Bearer token of the WHIP endpoint; never returned or logged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 4096))]
    pub token: Option<String>,
    /// Frames per second at most; default 30.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 60))]
    pub fps: Option<u8>,
    /// Video bitrate, kbit/s; default 4000.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 200, max = 20000))]
    pub bitrate_kbps: Option<u32>,
    /// What the device plays too, as a second track (1.9). `not_supported` when the device gives no sound.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sound: bool,
    /// The codec of the picture (1.9), H.264 when left out. A named one is the only one offered: a server that refuses it ends the stream with
    /// `server`. `not_supported` when it is HEVC or AV1 and no hardware encoder for it runs here (`host.check` `encoders`).
    #[serde(default, skip_serializing_if = "CodecChoice::is_h264")]
    pub codec: CodecChoice,
}

/// Params of `stream.stop`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StreamTarget {
    /// The stream's id from `stream.start`.
    #[schemars(length(min = 1, max = 64))]
    pub stream: String,
}

/// Where a stream's frames come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StreamSource {
    /// The GPU device's shared textures: NV12 and the encoder on the GPU, no pixel through the CPU.
    Textures,
    /// Pixels of the frame ring (a device drawn by the processor): NV12 on the CPU.
    Pixels,
}

/// A stream's life: `connecting` → `live` → `ended`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StreamState {
    /// The offer is posted, the WebRTC session is being set up.
    Connecting,
    /// Frames are sent.
    Live,
    /// Over; `reason` says why.
    Ended,
}

/// Why a stream ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// `stream.stop`.
    Stopped,
    /// The connection that started it closed.
    ClientGone,
    /// The device stopped (its frame ring closed).
    DeviceStopped,
    /// The WHIP server refused the offer or the WebRTC session failed.
    Server,
    /// The encoder or the frame source failed.
    Error,
}

/// A stream (`stream.start`, `stream.list`, event `stream.state`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StreamInfo {
    pub id: String,
    /// The device's id.
    pub device: String,
    /// For a token below `manage` (1.9) without the path, which often is a secret of the media server.
    pub url: String,
    pub state: StreamState,
    pub fps: u8,
    pub bitrate_kbps: u32,
    /// Whether the stream carries what the device plays (1.9). It becomes `false` when the server refuses the sound; the
    /// picture goes on.
    #[serde(default)]
    pub sound: bool,
    /// Why there is no sound though it was asked for, for people (1.9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_error: Option<String>,
    /// Known with `encoder`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<StreamSource>,
    /// The codec that is sent (1.9), known once the server has answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<VideoCodec>,
    /// The encoder's name, once it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoder: Option<String>,
    /// Whether the encoder is a hardware one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<bool>,
    /// Frames sent so far.
    pub frames: u64,
    pub started_at_ms: u64,
    /// With `ended`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<EndReason>,
    /// What failed, for people (with `server` and `error`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// How long the last frames took to leave (1.7); known once frames are sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency: Option<StreamLatency>,
}

/// From a frame's publication in the device's frame ring (its `time_us`) to the moment its encoded picture is
/// handed to WebRTC, over the last frames sent (1.7): the wait for the next frame slot at `fps`, the colour
/// conversion and the encoder. The network and the receiver's buffer come on top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StreamLatency {
    /// Median, microseconds.
    pub p50_us: u32,
    /// 95th percentile, microseconds.
    pub p95_us: u32,
    /// How many of the last frames the figures cover (at most 64).
    pub frames: u32,
}

/// Result of `stream.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StreamList {
    pub streams: Vec<StreamInfo>,
}
