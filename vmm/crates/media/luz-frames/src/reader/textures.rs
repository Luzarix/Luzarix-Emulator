// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Texture frames of a ring (lfr 1.1, ADR 0017): the writer's texture set, texture consumers, pixels of a
//! texture-only frame read back from the GPU.

use std::sync::atomic::Ordering;

#[cfg(windows)]
use luz_platform::media::textures::SharedTextures;

use super::{FrameMeta, FrameReader};
use crate::error::FrameError;
use crate::layout::*;

impl FrameReader {
    /// Registers as a texture consumer: woken like [`FrameReader::subscribe`], but the writer need not read
    /// pixels back for it. Only when the writer publishes textures.
    pub fn subscribe_textures(&mut self) -> Result<(), FrameError> {
        if self.textures().is_none() {
            return Err(FrameError::Layout(
                "the writer publishes no textures".into(),
            ));
        }
        self.register(CONSUMER_TEXTURES)
    }

    /// The writer's texture set, or None when it publishes pixels only.
    pub fn textures(&self) -> Option<TextureSet> {
        let features = self.section.u32_at(AT_FEATURES).load(Ordering::Acquire);
        if features & FEATURE_TEXTURES == 0 {
            return None;
        }
        let member = |offset| {
            self.section
                .u32_at(AT_TEXTURES + offset)
                .load(Ordering::Relaxed)
        };
        Some(TextureSet {
            adapter_luid: self
                .section
                .u64_at(AT_TEXTURES + TEX_ADAPTER_LUID)
                .load(Ordering::Relaxed),
            dxgi_format: member(TEX_DXGI_FORMAT),
            count: member(TEX_COUNT),
            width: member(TEX_WIDTH),
            height: member(TEX_HEIGHT),
        })
    }

    /// The frame's pixels into `dst` whatever the frame carries: the slot's pixels, or (Windows) its shared
    /// texture read back from the GPU. Returns the bytes per row of `dst`, or None when the frame was
    /// overwritten while read or cannot be read.
    pub fn read_pixels(&mut self, meta: &FrameMeta, dst: &mut Vec<u8>) -> Option<u32> {
        if meta.stride > 0 {
            return self.copy_pixels(meta, dst).then_some(meta.stride);
        }
        self.read_texture(meta, dst)?;
        // The writer reuses a frame's texture `count` frames later at the earliest.
        let count = u64::from(self.textures()?.count);
        (self.published() < meta.frame + count).then_some(meta.width * 4)
    }

    #[cfg(windows)]
    fn read_texture(&mut self, meta: &FrameMeta, dst: &mut Vec<u8>) -> Option<()> {
        let texture = meta.texture?;
        if self.gpu.is_none() {
            let set = self.textures()?;
            self.gpu = SharedTextures::open(&self.name, set.adapter_luid, set.count).ok();
        }
        self.gpu
            .as_mut()?
            .read_pixels(texture, meta.fence_value, dst)
            .ok()
    }

    #[cfg(not(windows))]
    fn read_texture(&mut self, _meta: &FrameMeta, _dst: &mut Vec<u8>) -> Option<()> {
        None
    }
}
