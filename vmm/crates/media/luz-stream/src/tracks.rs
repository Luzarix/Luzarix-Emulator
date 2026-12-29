// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The tracks of a session: the picture, and the sound when it was asked for (ADR 0043). Both carry the times of their
//! sources, which are of one clock, so a player can line them up.

use std::io;
use std::net::UdpSocket;
use std::time::{Duration, Instant};

use luz_platform::shared::monotonic_us;
use str0m::change::SdpApi;
use str0m::format::{Codec, CodecConfig, FormatParams};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid, Pt};

use crate::packets::Packet;
use crate::whip::{Next, Session};

/// The payload type browsers use for Opus.
const OPUS: u8 = 111;
/// A player keeps the tracks of one stream in step; a picture alone gets a random name.
const TOGETHER: &str = "luzarix";

/// The clock of the frame ring and of the sound's blocks (microseconds of this computer) as WebRTC wants it.
pub struct Clock {
    started: Instant,
    started_us: u64,
}

impl Clock {
    pub fn start() -> Clock {
        Clock {
            started: Instant::now(),
            started_us: monotonic_us(),
        }
    }

    /// `time_us` on the clock of the session and as a time of a track; what is older than the session is its start.
    pub fn at(&self, time_us: u64, frequency: Frequency) -> (Instant, MediaTime) {
        let passed = time_us.saturating_sub(self.started_us);
        let ticks = passed * u64::from(frequency.get()) / 1_000_000;
        let wall = self.started + Duration::from_micros(passed);
        (wall, MediaTime::new(ticks, frequency))
    }
}

/// Opus in stereo: `sprop-stereo` tells that the sender has two channels, and servers read it.
pub fn add_opus(codecs: &mut CodecConfig) {
    let format = FormatParams {
        min_p_time: Some(10),
        stereo: Some(true),
        sprop_stereo: Some(true),
        ..FormatParams::default()
    };
    let rate = Frequency::FORTY_EIGHT_KHZ;
    codecs.add_config(OPUS.into(), None, Codec::Opus, rate, Some(2), format);
}

/// Puts the picture, and with `sound` the sound, into an offer.
pub fn add(change: &mut SdpApi, sound: bool) -> (Mid, Option<Mid>) {
    let mut add = |kind| {
        let stream = sound.then(|| TOGETHER.to_string());
        change.add_media(kind, Direction::SendOnly, stream, None, None)
    };
    let picture = add(MediaKind::Video);
    (picture, sound.then(|| add(MediaKind::Audio)))
}

/// Wakes a session that waits for a datagram.
pub struct Waker {
    socket: UdpSocket,
}

impl Waker {
    pub fn wake(&self) {
        // A byte no protocol of WebRTC begins with; when it gets lost, the next picture wakes the session.
        let _ = self.socket.send(&[u8::MAX]);
    }
}

impl Session {
    /// Whether the server takes the sound that was offered.
    pub fn takes_sound(&self) -> bool {
        let track = self.sound.and_then(|mid| self.rtc.media(mid));
        track.is_some_and(|track| !track.disabled() && track.direction().is_sending())
    }

    pub fn waker(&self) -> io::Result<Waker> {
        let address = self.socket.local_addr()?;
        let socket = UdpSocket::bind((address.ip(), 0))?;
        socket.connect(address)?;
        Ok(Waker { socket })
    }

    /// Writes one unit of the picture shown at `time_us`, in the codec of [`Session::send_as`].
    pub fn write_picture(&mut self, time_us: u64, unit: Vec<u8>) -> Result<(), String> {
        let (wall, time) = self.clock.at(time_us, Frequency::NINETY_KHZ);
        let pt = self.pt.ok_or("the codec is not chosen")?;
        let writer = self
            .rtc
            .writer(self.mid)
            .ok_or("the video track is not negotiated")?;
        writer
            .write(pt, wall, time, unit)
            .map_err(|e| e.to_string())
    }

    /// Writes one Opus packet.
    pub fn write_sound(&mut self, packet: Packet) -> Result<(), String> {
        let (wall, time) = self.clock.at(packet.time_us, Frequency::FORTY_EIGHT_KHZ);
        let mid = self.sound.ok_or("the stream has no sound track")?;
        let writer = self
            .rtc
            .writer(mid)
            .ok_or("the sound track is not negotiated")?;
        let pt: Pt = writer
            .payload_params()
            .find(|p| p.spec().codec == Codec::Opus)
            .ok_or("the answer has no Opus")?
            .pt();
        writer
            .start_of_talkspurt(packet.starts)
            .write(pt, wall, time, packet.data)
            .map_err(|e| e.to_string())
    }

    /// Sends at once what was written; returns when the session next wants to be called.
    pub fn flush(&mut self) -> Next {
        self.pass_time()?;
        self.drive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_tracks_get_one_time() {
        let clock = Clock {
            started: Instant::now(),
            started_us: 5_000_000,
        };
        let (picture, time) = clock.at(6_500_000, Frequency::NINETY_KHZ);
        assert_eq!(time.numer(), 135_000);
        let (sound, time) = clock.at(6_500_000, Frequency::FORTY_EIGHT_KHZ);
        assert_eq!(time.numer(), 72_000);
        assert!(picture == sound && sound == clock.started + Duration::from_millis(1_500));
        // A still screen's picture is older than the stream.
        let (early, time) = clock.at(7, Frequency::NINETY_KHZ);
        assert_eq!((early, time.numer()), (clock.started, 0));
    }
}
