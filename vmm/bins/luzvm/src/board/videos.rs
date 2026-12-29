// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The videos of the device's apps (ADR 0041): the process that decodes them, and its state in the words of LVMP.

use std::sync::Arc;

use luz_agent::Log;
use luz_control::protocol::types::vm::{VideoCodec, VmVideo};
use luz_device::spec::DeviceSpec;
use luz_video::{Codec, HOST_PORT, Status, VideoDecoding};

/// The decoder of a device whose image can use it. Without one the device still runs: Android decodes by itself.
pub fn open(spec: &DeviceSpec, log: &Log) -> Option<Arc<VideoDecoding>> {
    if !spec.video_decoding {
        return None;
    }
    let pipe = format!(r"\\.\pipe\{}\vsock-{HOST_PORT}", spec.pipe_prefix());
    let started = std::env::current_exe()
        .and_then(|program| VideoDecoding::start(&program, &pipe, log.clone()));
    match started {
        Ok(videos) => Some(Arc::new(videos)),
        Err(error) => {
            log(&format!("video: Android decodes by itself: {error}"));
            None
        }
    }
}

pub fn status(now: Status) -> VmVideo {
    let name = |codec| match codec {
        Codec::Avc => VideoCodec::Avc,
        Codec::Hevc => VideoCodec::Hevc,
        Codec::Vp9 => VideoCodec::Vp9,
        Codec::Av1 => VideoCodec::Av1,
    };
    VmVideo {
        codecs: now
            .codecs
            .map(|codecs| codecs.into_iter().map(name).collect()),
        problem: now.problem,
    }
}
