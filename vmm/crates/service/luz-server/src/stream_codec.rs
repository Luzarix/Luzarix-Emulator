// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The codecs of streams (ADR 0048): what a client names, and what this computer encodes.

use luz_api::protocol::ErrorKind;
use luz_api::types::devices::GraphicsMode;
use luz_api::types::host::{GpuInfo, GpuTier, HostGpu, VideoEncoder};
use luz_api::types::stream::{CodecChoice, VideoCodec};
use luz_stream::{Codec, encoders};

use crate::methods::Context;
use crate::service::{Failure, fail};

pub(crate) fn typed(codec: Codec) -> VideoCodec {
    match codec {
        Codec::H264 => VideoCodec::H264,
        Codec::Hevc => VideoCodec::Hevc,
        Codec::Av1 => VideoCodec::Av1,
    }
}

/// The codec a client names for the screen of the running `device`; `not_supported` says why it cannot be sent.
pub(crate) fn named(
    ctx: &Context,
    device: &str,
    choice: CodecChoice,
) -> Result<Option<Codec>, Failure> {
    let codec = match choice.named() {
        None => return Ok(None),
        // Every player knows it, and the stream itself says what it cannot do.
        Some(VideoCodec::H264) => return Ok(Some(Codec::H264)),
        Some(VideoCodec::Hevc) => Codec::Hevc,
        Some(VideoCodec::Av1) => Codec::Av1,
    };
    let graphics = ctx.service.supervisor.live(device).graphics;
    let card = graphics.filter(|graphics| graphics.mode == GraphicsMode::Gpu);
    let adapter = card.and_then(|graphics| textures_on(graphics.gpu.as_deref()?));
    match encoders::check(adapter, codec) {
        Ok(()) => Ok(Some(codec)),
        Err(reason) => Err(fail(ErrorKind::NotSupported, reason).with_detail("codec")),
    }
}

/// The encoders of a device with `auto` graphics. `again`: each is tried anew.
pub(crate) fn encoders(gpu: &HostGpu, again: bool) -> Vec<VideoEncoder> {
    if again {
        encoders::forget();
    }
    let chosen = gpu.chosen.and_then(|index| gpu.gpus.get(index as usize));
    let card = chosen.filter(|_| gpu.tier == GpuTier::Vulkan);
    let listed = encoders::list(card.and_then(textures_on)).into_iter();
    let shown = listed.map(|encoder| VideoEncoder {
        codec: typed(encoder.codec),
        name: encoder.name,
        hardware: encoder.hardware,
    });
    shown.collect()
}

/// The LUID of a graphics card that shares its frames as textures: they are encoded where they are.
fn textures_on(gpu: &GpuInfo) -> Option<u64> {
    let luid = gpu.luid.as_ref().filter(|_| gpu.texture_frames)?;
    u64::from_str_radix(luid.strip_prefix("0x")?, 16).ok()
}
