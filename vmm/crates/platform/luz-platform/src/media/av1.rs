// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! AV1 Main as temporal units in the low-overhead format: OBUs that carry their sizes (ADR 0048).

const SEQUENCE_HEADER: u8 = 1;
const FRAME_HEADER: u8 = 3;
const FRAME: u8 = 6;

/// A key frame with its sequence header.
pub(super) fn is_key(unit: &[u8]) -> bool {
    let (mut rest, mut sequence) = (unit, false);
    while let Some((kind, body, after)) = first_unit(rest) {
        match kind {
            SEQUENCE_HEADER => sequence = true,
            // `show_existing_frame` (1 bit) is off, `frame_type` (2 bits) is a key frame.
            FRAME_HEADER | FRAME => {
                return sequence && body.first().is_some_and(|byte| byte >> 5 == 0);
            }
            _ => {}
        }
        rest = after;
    }
    false
}

/// The type and the body of the first OBU, and what follows it; `None` at the end or where the bytes are no OBU.
fn first_unit(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (head, mut rest) = bytes.split_first()?;
    if head & 0x80 != 0 {
        return None;
    }
    if head & 0b100 != 0 {
        rest = rest.get(1..)?; // the extension: layers, which nobody makes here
    }
    let mut size = rest.len();
    if head & 0b10 != 0 {
        (size, rest) = leb128(rest)?;
    }
    let (body, after) = rest.split_at_checked(size)?;
    Some((head >> 3 & 0xf, body, after))
}

/// A number in groups of 7 bits, the lowest first, and what follows it.
fn leb128(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = 0;
    for (i, byte) in bytes.iter().take(4).enumerate() {
        value |= usize::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some((value, &bytes[i + 1..]));
        }
    }
    None
}

#[cfg(windows)]
pub(super) mod settings {
    use windows::Win32::Media::MediaFoundation::{MFVideoFormat_AV1, eAVEncAV1VProfile_Main_420_8};
    use windows::core::GUID;

    pub const FORMAT: GUID = MFVideoFormat_AV1;
    pub const PROFILE: u32 = eAVEncAV1VProfile_Main_420_8.0 as u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An OBU of `kind` with a size.
    fn obu(kind: u8, body: &[u8]) -> Vec<u8> {
        [&[kind << 3 | 0b10, body.len() as u8], body].concat()
    }

    #[test]
    fn a_key_frame_has_its_sequence_header() {
        let (delimiter, sequence) = (obu(2, &[]), obu(SEQUENCE_HEADER, &[0, 1, 2]));
        // A key frame that is shown, and one that follows another.
        let (key, inter) = (obu(FRAME, &[0x10, 5]), obu(FRAME, &[0x30, 5]));
        assert!(is_key(&[&delimiter[..], &sequence, &key].concat()));
        assert!(!is_key(&[&delimiter[..], &sequence, &inter].concat()));
        assert!(!is_key(&[&delimiter[..], &key].concat()));
        assert!(!is_key(&[]) && !is_key(&[0xff, 1, 2]) && !is_key(&[0x0a, 200, 1]));
    }

    #[test]
    fn long_units_are_passed_over() {
        let long = [&[SEQUENCE_HEADER << 3 | 0b10, 0x80, 0x01], &[0; 128][..]].concat();
        assert!(is_key(&[long, obu(FRAME_HEADER, &[0x10])].concat()));
    }
}
