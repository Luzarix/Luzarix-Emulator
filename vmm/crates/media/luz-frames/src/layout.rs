// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The bytes of `lfr/1` (`docs/frames.md`, "Layout"): header members, the slot table, sizes, names;
//! minor 1 adds texture frames (ADR 0017).

/// `LFR1`.
pub const MAGIC: u32 = u32::from_le_bytes(*b"LFR1");
pub const MAJOR: u16 = 1;
pub const MINOR: u16 = 1;
pub const HEADER_SIZE: usize = 4096;
/// Slots a writer creates; readers accept `MIN_SLOTS..=MAX_SLOTS`.
pub const WRITER_SLOTS: u32 = 3;
pub const MIN_SLOTS: u32 = 2;
pub const MAX_SLOTS: u32 = 4;
pub const MAX_CONSUMERS: usize = 8;
pub const PAGE: usize = 4096;

pub const STATE_OPEN: u32 = 1;
pub const STATE_CLOSED: u32 = 2;

// Header members.
pub const AT_MAGIC: usize = 0;
pub const AT_VERSION: usize = 4;
pub const AT_HEADER_SIZE: usize = 8;
pub const AT_SLOT_COUNT: usize = 12;
pub const AT_SLOT_SIZE: usize = 16;
pub const AT_SLOT_OFFSET: usize = 24;
pub const AT_WRITER_PID: usize = 32;
pub const AT_STATE: usize = 36;
pub const AT_PUBLISHED: usize = 40;
pub const AT_LATEST: usize = 48;
pub const AT_CONSUMERS: usize = 64;
pub const AT_SLOTS: usize = 128;
pub const SLOT_ENTRY: usize = 64;

// Members of a slot table entry.
pub const SLOT_SEQ: usize = 0;
pub const SLOT_FRAME: usize = 8;
pub const SLOT_TIME_US: usize = 16;
pub const SLOT_WIDTH: usize = 24;
pub const SLOT_HEIGHT: usize = 28;
pub const SLOT_STRIDE: usize = 32;
pub const SLOT_FORMAT: usize = 36;

// lfr 1.1 (ADR 0017): texture frames. Readers look at these only when `features` has the bit.
pub const AT_FEATURES: usize = 52;
/// `features` bit: the writer publishes texture frames.
pub const FEATURE_TEXTURES: u32 = 1;
/// The texture block of the header.
pub const AT_TEXTURES: usize = 384;
pub const TEX_ADAPTER_LUID: usize = 0;
pub const TEX_DXGI_FORMAT: usize = 8;
pub const TEX_COUNT: usize = 12;
pub const TEX_WIDTH: usize = 16;
pub const TEX_HEIGHT: usize = 20;
pub const TEXTURE_BLOCK: usize = 64;
/// Slot entry: 1 + the texture holding the frame, 0 = none.
pub const SLOT_TEXTURE: usize = 40;
/// Slot entry: the ring fence's value at which the frame is complete in its texture.
pub const SLOT_FENCE_VALUE: usize = 48;
/// Consumer entry bit: a texture consumer, which needs no pixels.
pub const CONSUMER_TEXTURES: u64 = 1 << 32;
pub const CONSUMER_PID: u64 = 0xffff_ffff;
/// `DXGI_FORMAT_R8G8B8A8_UNORM`, the format of the textures.
pub const DXGI_FORMAT_R8G8B8A8_UNORM: u32 = 28;

// The 1.1 members fit the reserved bytes of 1.0.
const _: () = assert!(AT_TEXTURES + TEXTURE_BLOCK <= HEADER_SIZE);
const _: () = assert!(SLOT_TEXTURE + 4 <= SLOT_FENCE_VALUE && SLOT_FENCE_VALUE + 8 <= SLOT_ENTRY);
const _: () = assert!(AT_FEATURES + 4 <= AT_CONSUMERS);

/// Pixel format of a frame (DRM fourcc).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Bytes R, G, B, X: the `lvb/1` scanout (RGBA8888, alpha ignored).
    Xb24,
    /// Bytes R, G, B, A.
    Ab24,
    /// Any other fourcc, kept as is.
    Other(u32),
}

impl Format {
    pub const XB24: u32 = u32::from_le_bytes(*b"XB24");
    pub const AB24: u32 = u32::from_le_bytes(*b"AB24");

    pub fn from_fourcc(fourcc: u32) -> Format {
        match fourcc {
            Self::XB24 => Format::Xb24,
            Self::AB24 => Format::Ab24,
            other => Format::Other(other),
        }
    }

    pub fn fourcc(self) -> u32 {
        match self {
            Format::Xb24 => Self::XB24,
            Format::Ab24 => Self::AB24,
            Format::Other(other) => other,
        }
    }
}

/// Offset of `member` in the slot table entry of `slot`.
pub fn slot_entry(slot: u32, member: usize) -> usize {
    AT_SLOTS + slot as usize * SLOT_ENTRY + member
}

/// Offset of the consumer entry `index`.
pub fn consumer_entry(index: usize) -> usize {
    AT_CONSUMERS + index * 8
}

/// Bytes of one slot for a frame of `stride` × `height`, rounded up to whole pages.
pub fn slot_size(stride: u32, height: u32) -> usize {
    (stride as usize * height as usize).div_ceil(PAGE) * PAGE
}

/// Bytes of a ring with `slots` slots of `slot_size` bytes.
pub fn ring_size(slots: u32, slot_size: usize) -> usize {
    HEADER_SIZE + slots as usize * slot_size
}

/// The ring of display `index` of a device (Windows session namespace).
pub fn ring_name(device_uuid: &str, index: u8) -> String {
    format!("Local\\luzarix-frames-{device_uuid}-{index}")
}

/// The event of consumer `index` of `ring`.
pub fn consumer_event_name(ring: &str, index: usize) -> String {
    format!("{ring}-c{index}")
}

/// The shared texture `index` of `ring` (lfr 1.1).
pub fn texture_name(ring: &str, index: u32) -> String {
    format!("{ring}-t{index}")
}

/// The shared fence of `ring` (lfr 1.1).
pub fn fence_name(ring: &str) -> String {
    format!("{ring}-f")
}

/// The texture set a writer publishes (lfr 1.1 header block).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureSet {
    /// LUID of the DXGI adapter the textures live on.
    pub adapter_luid: u64,
    pub dxgi_format: u32,
    pub count: u32,
    pub width: u32,
    pub height: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_members_fit_the_header() {
        assert_eq!(consumer_entry(MAX_CONSUMERS), AT_SLOTS);
        assert!(slot_entry(MAX_SLOTS, 0) <= HEADER_SIZE);
        assert_eq!(MAGIC.to_le_bytes(), *b"LFR1");
        assert_eq!(slot_entry(MAX_SLOTS, 0), AT_TEXTURES);
    }

    #[test]
    fn sizes_and_names() {
        assert_eq!(slot_size(720 * 4, 1280), 3_686_400);
        assert_eq!(slot_size(4, 1), PAGE);
        assert_eq!(ring_size(3, PAGE), HEADER_SIZE + 3 * PAGE);
        assert_eq!(ring_name("u", 0), "Local\\luzarix-frames-u-0");
        assert_eq!(consumer_event_name("r", 7), "r-c7");
        assert_eq!(texture_name("r", 2), "r-t2");
        assert_eq!(fence_name("r"), "r-f");
        assert_eq!(Format::from_fourcc(Format::XB24), Format::Xb24);
        assert_eq!(Format::Other(5).fourcc(), 5);
    }
}
