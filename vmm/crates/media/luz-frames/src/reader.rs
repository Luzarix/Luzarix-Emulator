// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Reader of a frame ring (`docs/frames.md`, "Reader").

use std::sync::atomic::{Ordering, fence};
use std::thread;
use std::time::Duration;

#[cfg(windows)]
use luz_platform::media::textures::SharedTextures;
use luz_platform::shared::{NamedEvent, SharedSection, process_alive};

use crate::error::FrameError;
use crate::layout::*;

mod textures;

/// The newest complete frame, as read from its slot table entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameMeta {
    pub frame: u64,
    pub time_us: u64,
    pub width: u32,
    pub height: u32,
    /// 0 when the slot carries no pixels (a texture frame only, lfr 1.1).
    pub stride: u32,
    pub format: Format,
    /// The shared texture holding the frame (lfr 1.1), if the writer published one.
    pub texture: Option<u32>,
    /// The ring fence's value at which the frame is complete in `texture`.
    pub fence_value: u64,
    slot: u32,
    seq: u64,
}

impl FrameMeta {
    /// Bytes of the frame's pixels: `height` rows of `stride`.
    pub fn len(&self) -> usize {
        self.stride as usize * self.height as usize
    }

    /// Whether the frame has no pixels.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

struct Consumer {
    index: usize,
    entry: u64,
    event: NamedEvent,
}

/// An open ring. Dropping it gives its consumer entry back.
pub struct FrameReader {
    name: String,
    section: SharedSection,
    slot_count: u32,
    slot_size: usize,
    slot_offset: usize,
    consumer: Option<Consumer>,
    /// The writer's shared textures, opened for the first texture frame read back (Windows).
    #[cfg(windows)]
    gpu: Option<SharedTextures>,
}

impl FrameReader {
    /// Opens the ring `name` and checks its header.
    pub fn open(name: &str) -> Result<FrameReader, FrameError> {
        let section = SharedSection::open(name).map_err(FrameError::Open)?;
        if section.len() < HEADER_SIZE || section.u32_at(AT_MAGIC).load(Ordering::Acquire) != MAGIC
        {
            return Err(FrameError::Layout("not a frame ring".into()));
        }
        let major = section.u32_at(AT_VERSION).load(Ordering::Relaxed) & 0xffff;
        if major != u32::from(MAJOR) {
            return Err(FrameError::Layout(format!(
                "major {major}, this reader speaks {MAJOR}"
            )));
        }
        let slot_count = section.u32_at(AT_SLOT_COUNT).load(Ordering::Relaxed);
        let slot_size = section.u64_at(AT_SLOT_SIZE).load(Ordering::Relaxed) as usize;
        let slot_offset = section.u64_at(AT_SLOT_OFFSET).load(Ordering::Relaxed) as usize;
        let fits = (MIN_SLOTS..=MAX_SLOTS).contains(&slot_count)
            && slot_offset >= HEADER_SIZE
            && slot_offset + slot_count as usize * slot_size <= section.len();
        if !fits {
            return Err(FrameError::Layout(format!(
                "{slot_count} slots of {slot_size} bytes at {slot_offset} do not fit {} bytes",
                section.len()
            )));
        }
        Ok(FrameReader {
            name: name.to_string(),
            section,
            slot_count,
            slot_size,
            slot_offset,
            consumer: None,
            #[cfg(windows)]
            gpu: None,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Registers as a consumer with an own event, so `wait` wakes on every published frame; the
    /// writer keeps publishing pixels for it. An entry whose process has ended is taken over.
    pub fn subscribe(&mut self) -> Result<(), FrameError> {
        self.register(0)
    }

    fn register(&mut self, kind: u64) -> Result<(), FrameError> {
        if self.consumer.is_some() {
            return Ok(());
        }
        let value = u64::from(std::process::id()) | kind;
        for index in 0..MAX_CONSUMERS {
            let entry = self.section.u64_at(consumer_entry(index));
            let holder = entry.load(Ordering::Acquire);
            if holder != 0 && process_alive((holder & CONSUMER_PID) as u32) {
                continue;
            }
            let event = NamedEvent::create(&consumer_event_name(&self.name, index))
                .map_err(FrameError::Open)?;
            if entry
                .compare_exchange(holder, value, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                self.consumer = Some(Consumer {
                    index,
                    entry: value,
                    event,
                });
                return Ok(());
            }
        }
        Err(FrameError::NoConsumerEntry)
    }

    /// The consumer event's OS handle, for waiting on several objects at once.
    pub fn event_handle(&self) -> Option<isize> {
        self.consumer.as_ref().map(|consumer| consumer.event.raw())
    }

    /// Waits for the next publication (subscribed) or sleeps for up to a vertical blank (not
    /// subscribed); true when a frame newer than `seen` is there.
    pub fn wait(&self, seen: u64, timeout: Duration) -> bool {
        match &self.consumer {
            Some(consumer) => {
                consumer.event.wait(timeout);
            }
            None => thread::sleep(timeout.min(Duration::from_millis(16))),
        }
        self.published() > seen
    }

    /// Frames published so far.
    pub fn published(&self) -> u64 {
        self.section.u64_at(AT_PUBLISHED).load(Ordering::Acquire)
    }

    /// The writer ended or replaced the ring: reopen it by name.
    pub fn closed(&self) -> bool {
        self.section.u32_at(AT_STATE).load(Ordering::Acquire) == STATE_CLOSED
    }

    /// The newest complete frame, or None when there is none yet or its slot is being written.
    pub fn newest(&self) -> Option<FrameMeta> {
        if self.published() == 0 {
            return None;
        }
        let slot = self.section.u32_at(AT_LATEST).load(Ordering::Acquire);
        if slot >= self.slot_count {
            return None;
        }
        let at = |member| slot_entry(slot, member);
        let seq = self.section.u64_at(at(SLOT_SEQ)).load(Ordering::Acquire);
        if seq & 1 == 1 {
            return None;
        }
        let textures = self.textures();
        let texture = textures.and_then(|set| {
            let value = self
                .section
                .u32_at(at(SLOT_TEXTURE))
                .load(Ordering::Relaxed);
            (value != 0 && value <= set.count).then(|| value - 1)
        });
        let meta = FrameMeta {
            frame: self.section.u64_at(at(SLOT_FRAME)).load(Ordering::Relaxed),
            time_us: self
                .section
                .u64_at(at(SLOT_TIME_US))
                .load(Ordering::Relaxed),
            width: self.section.u32_at(at(SLOT_WIDTH)).load(Ordering::Relaxed),
            height: self.section.u32_at(at(SLOT_HEIGHT)).load(Ordering::Relaxed),
            stride: self.section.u32_at(at(SLOT_STRIDE)).load(Ordering::Relaxed),
            format: Format::from_fourcc(
                self.section.u32_at(at(SLOT_FORMAT)).load(Ordering::Relaxed),
            ),
            texture,
            fence_value: if texture.is_some() {
                self.section
                    .u64_at(at(SLOT_FENCE_VALUE))
                    .load(Ordering::Relaxed)
            } else {
                0
            },
            slot,
            seq,
        };
        let pixels = meta.len() <= self.slot_size && meta.stride >= meta.width * 4;
        let texture_only = meta.stride == 0 && meta.texture.is_some();
        (pixels || texture_only).then_some(meta)
    }

    /// Address of the frame's pixels, for an API that reads them itself (a GPU upload); call
    /// [`FrameReader::still_valid`] afterwards.
    pub fn pixels(&self, meta: &FrameMeta) -> *const u8 {
        self.section.as_ptr(self.slot_start(meta.slot), meta.len())
    }

    /// Copies the frame's pixels into `dst` (resized); false when the frame was overwritten
    /// while copied.
    pub fn copy_pixels(&self, meta: &FrameMeta, dst: &mut Vec<u8>) -> bool {
        dst.resize(meta.len(), 0);
        self.section.read(self.slot_start(meta.slot), dst);
        self.still_valid(meta)
    }

    /// Whether the frame's slot was left alone since `meta` was read (seqlock check).
    pub fn still_valid(&self, meta: &FrameMeta) -> bool {
        fence(Ordering::Acquire);
        self.section
            .u64_at(slot_entry(meta.slot, SLOT_SEQ))
            .load(Ordering::Relaxed)
            == meta.seq
    }

    fn slot_start(&self, slot: u32) -> usize {
        self.slot_offset + slot as usize * self.slot_size
    }
}

impl Drop for FrameReader {
    fn drop(&mut self) {
        if let Some(consumer) = self.consumer.take() {
            let entry = self.section.u64_at(consumer_entry(consumer.index));
            let _ = entry.compare_exchange(consumer.entry, 0, Ordering::AcqRel, Ordering::Relaxed);
        }
    }
}
