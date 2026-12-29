// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! HEVC Main as Annex B access units (ADR 0048).

use super::codec::nal_heads;

const VPS: u8 = 32;
const SPS: u8 = 33;
const PPS: u8 = 34;
/// BLA, IDR and CRA pictures: decoding can begin with each.
const RANDOM_ACCESS: std::ops::RangeInclusive<u8> = 16..=21;

/// A picture that needs no other, with its parameter sets.
pub(super) fn is_key(unit: &[u8]) -> bool {
    let types: Vec<u8> = nal_heads(unit)
        .iter()
        .map(|head| head >> 1 & 0x3f)
        .collect();
    let picture = types.iter().any(|kind| RANDOM_ACCESS.contains(kind));
    picture && [VPS, SPS, PPS].iter().all(|kind| types.contains(kind))
}

#[cfg(windows)]
pub(super) mod settings {
    use windows::Win32::Media::MediaFoundation::{
        MFVideoFormat_HEVC, eAVEncH265VProfile_Main_420_8,
    };
    use windows::core::GUID;

    pub const FORMAT: GUID = MFVideoFormat_HEVC;
    pub const PROFILE: u32 = eAVEncH265VProfile_Main_420_8.0 as u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_frame_has_its_parameter_sets() {
        // VPS, SPS, PPS and an IDR picture; then a picture that follows another one.
        let sets = [0, 0, 0, 1, 0x40, 1, 0, 0, 1, 0x42, 1, 0, 0, 1, 0x44, 1];
        let key = [&sets[..], &[0, 0, 1, 0x26, 1, 7]].concat();
        assert!(is_key(&key));
        assert!(!is_key(&sets) && !is_key(&key[sets.len()..]));
        assert!(!is_key(&[&sets[..], &[0, 0, 1, 0x02, 1, 7]].concat()));
    }
}
