// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! H.264 Main as Annex B access units.

use super::codec::nal_heads;

const IDR: u8 = 5;
const SPS: u8 = 7;
const PPS: u8 = 8;

/// A key frame with its parameter sets.
pub(super) fn is_key(unit: &[u8]) -> bool {
    let types: Vec<u8> = nal_heads(unit).iter().map(|head| head & 0x1f).collect();
    [SPS, PPS, IDR].iter().all(|kind| types.contains(kind))
}

#[cfg(windows)]
pub(super) mod settings {
    use windows::Win32::Media::MediaFoundation::{MFVideoFormat_H264, eAVEncH264VProfile_Main};
    use windows::core::GUID;

    pub const FORMAT: GUID = MFVideoFormat_H264;
    pub const PROFILE: u32 = eAVEncH264VProfile_Main.0 as u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_frame_has_its_parameter_sets() {
        let key = [0, 0, 0, 1, 0x67, 9, 0, 0, 1, 0x68, 1, 0, 0, 1, 0x65, 7];
        assert!(is_key(&key));
        assert!(!is_key(&key[11..]), "nothing tells how to read it");
        assert!(!is_key(&[0, 0, 0, 1, 0x41, 9]));
    }
}
