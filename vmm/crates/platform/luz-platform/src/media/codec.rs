// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The codecs of a screen stream (ADR 0048). What differs between them is in a module of each: `h264`, `hevc`, `av1`.

use super::{av1, h264, hevc};

/// How a picture is encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Codec {
    H264,
    Hevc,
    Av1,
}

impl Codec {
    /// The one with the best picture for the same bits first.
    pub const ALL: [Codec; 3] = [Codec::Av1, Codec::Hevc, Codec::H264];

    /// For people.
    pub fn name(self) -> &'static str {
        match self {
            Codec::H264 => "H.264",
            Codec::Hevc => "HEVC",
            Codec::Av1 => "AV1",
        }
    }

    /// The word for programs: `h264`, `hevc`, `av1`.
    pub fn word(self) -> &'static str {
        match self {
            Codec::H264 => "h264",
            Codec::Hevc => "hevc",
            Codec::Av1 => "av1",
        }
    }

    pub fn of_word(word: &str) -> Option<Codec> {
        Codec::ALL.into_iter().find(|codec| codec.word() == word)
    }

    /// Whether a receiver can begin with this unit of an encoder: a key frame with everything needed to read it.
    pub fn is_key(self, unit: &[u8]) -> bool {
        match self {
            Codec::H264 => h264::is_key(unit),
            Codec::Hevc => hevc::is_key(unit),
            Codec::Av1 => av1::is_key(unit),
        }
    }
}

/// The first byte of every NAL unit in an Annex B access unit (`00 00 01` / `00 00 00 01` start codes).
pub(super) fn nal_heads(unit: &[u8]) -> Vec<u8> {
    let mut heads = Vec::new();
    let mut i = 0;
    while i + 3 < unit.len() {
        if unit[i] == 0 && unit[i + 1] == 0 && unit[i + 2] == 1 {
            heads.push(unit[i + 3]);
            i += 3;
        }
        i += 1;
    }
    heads
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_read_back() {
        for codec in Codec::ALL {
            assert_eq!(Codec::of_word(codec.word()), Some(codec));
        }
        assert_eq!(Codec::of_word("vp9"), None);
    }

    #[test]
    fn units_of_a_nal_stream_are_found() {
        let unit = [0, 0, 0, 1, 0x67, 9, 0, 0, 1, 0x68, 1, 0, 0, 1, 0x65];
        assert_eq!(nal_heads(&unit), vec![0x67, 0x68, 0x65]);
    }
}
