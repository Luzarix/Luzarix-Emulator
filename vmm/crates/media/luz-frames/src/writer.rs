// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Writer of a frame ring (`docs/frames.md`, "Writer"): `luzvm` publishes its scanouts with it; the
//! interim crosvm patch 0009 implements the same steps.

use std::sync::atomic::{Ordering, fence};

use luz_platform::shared::{NamedEvent, SharedSection, monotonic_us};

use crate::error::FrameError;
use crate::layout::*;

/// A ring this process writes. Dropping it marks the ring closed and wakes the consumers.
pub struct FrameWriter {
    name: String,
    section: SharedSection,
    width: u32,
    height: u32,
    stride: u32,
    slot_size: usize,
    textures: Option<TextureSet>,
    consumers: [Option<(u32, NamedEvent)>; MAX_CONSUMERS],
}

impl FrameWriter {
    /// Creates the ring `name` for frames of `width` × `height` (XB24, rows of `width × 4` bytes).
    /// A ring of the same name a consumer still holds is taken over when its slots have the same size.
    pub fn create(name: &str, width: u32, height: u32) -> Result<FrameWriter, FrameError> {
        let stride = width * 4;
        let slot_size = slot_size(stride, height);
        let (section, existed) = SharedSection::create(name, ring_size(WRITER_SLOTS, slot_size))
            .map_err(FrameError::Open)?;
        let writer = FrameWriter {
            name: name.to_string(),
            section,
            width,
            height,
            stride,
            slot_size,
            textures: None,
            consumers: Default::default(),
        };
        if existed && !writer.fits_existing() {
            return Err(FrameError::Layout(format!(
                "{name}: an older ring of another size is open"
            )));
        }
        writer.write_header();
        Ok(writer)
    }

    fn fits_existing(&self) -> bool {
        let header = &self.section;
        header.u32_at(AT_MAGIC).load(Ordering::Acquire) == 0
            || (header.u32_at(AT_SLOT_COUNT).load(Ordering::Relaxed) == WRITER_SLOTS
                && header.u64_at(AT_SLOT_SIZE).load(Ordering::Relaxed) as usize == self.slot_size)
    }

    fn write_header(&self) {
        let header = &self.section;
        header
            .u32_at(AT_VERSION)
            .store(u32::from(MAJOR) | u32::from(MINOR) << 16, Ordering::Relaxed);
        header
            .u32_at(AT_HEADER_SIZE)
            .store(HEADER_SIZE as u32, Ordering::Relaxed);
        header
            .u32_at(AT_SLOT_COUNT)
            .store(WRITER_SLOTS, Ordering::Relaxed);
        header
            .u64_at(AT_SLOT_SIZE)
            .store(self.slot_size as u64, Ordering::Relaxed);
        header
            .u64_at(AT_SLOT_OFFSET)
            .store(HEADER_SIZE as u64, Ordering::Relaxed);
        header
            .u32_at(AT_WRITER_PID)
            .store(std::process::id(), Ordering::Relaxed);
        header.u32_at(AT_STATE).store(STATE_OPEN, Ordering::Relaxed);
        header.u32_at(AT_FEATURES).store(0, Ordering::Relaxed);
        header.u32_at(AT_MAGIC).store(MAGIC, Ordering::Release);
    }

    /// Announces the shared textures (lfr 1.1): frames published with
    /// [`FrameWriter::publish_texture`] name one of them.
    pub fn enable_textures(&mut self, set: TextureSet) {
        let at = |member| AT_TEXTURES + member;
        let header = &self.section;
        header
            .u64_at(at(TEX_ADAPTER_LUID))
            .store(set.adapter_luid, Ordering::Relaxed);
        header
            .u32_at(at(TEX_DXGI_FORMAT))
            .store(set.dxgi_format, Ordering::Relaxed);
        header
            .u32_at(at(TEX_COUNT))
            .store(set.count, Ordering::Relaxed);
        header
            .u32_at(at(TEX_WIDTH))
            .store(set.width, Ordering::Relaxed);
        header
            .u32_at(at(TEX_HEIGHT))
            .store(set.height, Ordering::Relaxed);
        header
            .u32_at(AT_FEATURES)
            .store(FEATURE_TEXTURES, Ordering::Release);
        self.textures = Some(set);
    }

    /// Whether a frame needs its pixels: no textures, or a registered consumer reads pixels.
    pub fn wants_pixels(&self) -> bool {
        self.textures.is_none()
            || (0..MAX_CONSUMERS).any(|index| {
                let entry = self
                    .section
                    .u64_at(consumer_entry(index))
                    .load(Ordering::Acquire);
                entry & CONSUMER_PID != 0 && entry & CONSUMER_TEXTURES == 0
            })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Publishes one frame: `height` rows of `stride` bytes from `pixels` (at least `width × 4` per row).
    pub fn publish(&mut self, pixels: &[u8], stride: u32) -> Result<u64, FrameError> {
        self.publish_frame(Some((pixels, stride)), None)
    }

    /// Publishes a frame held by shared texture `texture`, complete at the ring fence's
    /// `fence_value` (lfr 1.1); `pixels` too when [`FrameWriter::wants_pixels`].
    pub fn publish_texture(
        &mut self,
        texture: u32,
        fence_value: u64,
        pixels: Option<(&[u8], u32)>,
    ) -> Result<u64, FrameError> {
        match self.textures {
            Some(set) if texture < set.count => {}
            _ => return Err(FrameError::Layout(format!("no shared texture {texture}"))),
        }
        self.publish_frame(pixels, Some((texture, fence_value)))
    }

    fn publish_frame(
        &mut self,
        pixels: Option<(&[u8], u32)>,
        texture: Option<(u32, u64)>,
    ) -> Result<u64, FrameError> {
        let row = self.stride as usize;
        if let Some((pixels, stride)) = pixels
            && ((stride as usize) < row
                || pixels.len() < stride as usize * (self.height as usize - 1) + row)
        {
            return Err(FrameError::Layout("pixels smaller than the frame".into()));
        }
        let published = self.section.u64_at(AT_PUBLISHED).load(Ordering::Relaxed);
        let slot = if published == 0 {
            0
        } else {
            (self.section.u32_at(AT_LATEST).load(Ordering::Relaxed) + 1) % WRITER_SLOTS
        };
        let seq = self.section.u64_at(slot_entry(slot, SLOT_SEQ));
        seq.store(seq.load(Ordering::Relaxed) | 1, Ordering::Relaxed);
        fence(Ordering::Release);
        let start = HEADER_SIZE + slot as usize * self.slot_size;
        if let Some((pixels, stride)) = pixels {
            for y in 0..self.height as usize {
                let src = &pixels[y * stride as usize..y * stride as usize + row];
                self.section.write(start + y * row, src);
            }
        }
        let frame = published + 1;
        self.fill_entry(slot, frame, pixels.is_some(), texture);
        seq.fetch_add(1, Ordering::Release);
        self.section
            .u32_at(AT_LATEST)
            .store(slot, Ordering::Release);
        self.section
            .u64_at(AT_PUBLISHED)
            .store(frame, Ordering::Release);
        self.wake_consumers();
        Ok(frame)
    }

    /// The slot table entry of a frame being published (its seqlock is odd).
    fn fill_entry(&self, slot: u32, frame: u64, has_pixels: bool, texture: Option<(u32, u64)>) {
        let at = |member| slot_entry(slot, member);
        let section = &self.section;
        section
            .u64_at(at(SLOT_FRAME))
            .store(frame, Ordering::Relaxed);
        section
            .u64_at(at(SLOT_TIME_US))
            .store(monotonic_us(), Ordering::Relaxed);
        section
            .u32_at(at(SLOT_WIDTH))
            .store(self.width, Ordering::Relaxed);
        section
            .u32_at(at(SLOT_HEIGHT))
            .store(self.height, Ordering::Relaxed);
        let stride = if has_pixels { self.stride } else { 0 };
        section
            .u32_at(at(SLOT_STRIDE))
            .store(stride, Ordering::Relaxed);
        let (texture_entry, fence_value) =
            texture.map_or((0, 0), |(index, value)| (index + 1, value));
        section
            .u32_at(at(SLOT_TEXTURE))
            .store(texture_entry, Ordering::Relaxed);
        section
            .u64_at(at(SLOT_FENCE_VALUE))
            .store(fence_value, Ordering::Relaxed);
        section
            .u32_at(at(SLOT_FORMAT))
            .store(Format::XB24, Ordering::Relaxed);
    }

    /// Sets every registered consumer's event; an event that cannot be opened frees its entry.
    fn wake_consumers(&mut self) {
        for index in 0..MAX_CONSUMERS {
            let entry = self.section.u64_at(consumer_entry(index));
            let value = entry.load(Ordering::Acquire);
            let pid = (value & CONSUMER_PID) as u32;
            match &self.consumers[index] {
                Some((cached, event)) if *cached == pid => {
                    event.set();
                    continue;
                }
                _ => self.consumers[index] = None,
            }
            if pid == 0 {
                continue;
            }
            match NamedEvent::open(&consumer_event_name(&self.name, index)) {
                Ok(event) => {
                    event.set();
                    self.consumers[index] = Some((pid, event));
                }
                Err(_) => {
                    let _ = entry.compare_exchange(value, 0, Ordering::AcqRel, Ordering::Relaxed);
                }
            }
        }
    }
}

impl Drop for FrameWriter {
    fn drop(&mut self) {
        self.section
            .u32_at(AT_STATE)
            .store(STATE_CLOSED, Ordering::Release);
        self.wake_consumers();
    }
}
