// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The picture's codec between this computer and the server (ADR 0048): the offer lists what we can send, the answer what the
//! server takes, both with the best first.

use luz_platform::media::Codec;
use str0m::RtcConfig;
use str0m::format;
use str0m::media::Pt;

use crate::whip::Session;

/// H.264 Main in `profile-level-id`.
const MAIN: u32 = 0x4d;

/// `codecs` as people read them.
pub fn names(codecs: &[Codec]) -> String {
    let names: Vec<_> = codecs.iter().map(|codec| codec.name()).collect();
    names.join(", ")
}

/// Offers `codecs` in their order.
pub fn enable(config: RtcConfig, codecs: &[Codec]) -> RtcConfig {
    codecs.iter().fold(config, |config, codec| match codec {
        Codec::H264 => config.enable_h264(true),
        Codec::Hevc => config.enable_h265(true),
        Codec::Av1 => config.enable_av1(true),
    })
}

fn ours(codec: format::Codec) -> Option<Codec> {
    match codec {
        format::Codec::H264 => Some(Codec::H264),
        format::Codec::H265 => Some(Codec::Hevc),
        format::Codec::Av1 => Some(Codec::Av1),
        _ => None,
    }
}

impl Session {
    /// What the server takes, in the order of its answer; nothing when it refused the picture.
    pub fn codecs(&self) -> Vec<Codec> {
        let mut codecs = Vec::new();
        let track = self.rtc.media(self.mid);
        let Some(track) = track.filter(|t| !t.disabled() && t.direction().is_sending()) else {
            return codecs;
        };
        for pt in track.remote_pts() {
            let codec = self
                .payloads()
                .find(|(of, _)| of == pt)
                .map(|(_, spec)| spec.codec);
            if let Some(codec) = codec.and_then(ours)
                && !codecs.contains(&codec)
            {
                codecs.push(codec);
            }
        }
        codecs
    }

    /// Chooses the codec of the units that are written from now on.
    pub fn send_as(&mut self, codec: Codec) -> Result<(), String> {
        let track = self.rtc.media(self.mid);
        let taken = track.map_or(&[][..], |track| track.remote_pts());
        let fits = |(pt, spec): &(Pt, format::CodecSpec)| {
            taken.contains(pt) && ours(spec.codec) == Some(codec)
        };
        let fitting: Vec<_> = self.payloads().filter(fits).collect();
        // The encoders make Main: its payload type when the answer has one, else any H.264 one.
        let main = fitting.iter().find(|(_, spec)| {
            let profile = spec.format.profile_level_id;
            profile.is_some_and(|id| id >> 16 == MAIN)
        });
        let chosen = main.or(fitting.first()).map(|(pt, _)| *pt);
        self.pt = Some(chosen.ok_or_else(|| format!("the answer has no {}", codec.name()))?);
        Ok(())
    }

    /// Every payload type of the session with what it stands for.
    fn payloads(&self) -> impl Iterator<Item = (Pt, format::CodecSpec)> {
        let params = self.rtc.codec_config().params().iter();
        params.map(|params| (params.pt(), params.spec()))
    }
}

#[cfg(test)]
#[path = "codecs_tests.rs"]
mod tests;
