// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Blocks of sound (`audio.listen`) → Opus packets of 20 ms (ADR 0043), each with the time of its first sample. A short hole
//! is filled with silence, a long one stops the track until something plays again; meanwhile a silent packet now and then
//! tells the server that the track is there.

use std::panic::{AssertUnwindSafe, catch_unwind};

use luz_sound::{Block, RATE};
use opus_pure::{Application, MAX_PACKET_BYTES, OpusEncoder, RateControl};

const BITRATE: i32 = 96_000;
const CHANNELS: usize = 2;
/// Frames of a packet: 20 ms.
const FRAMES: usize = 960;
const PACKET_US: u64 = 20_000;
/// Nothing came for this long: the track stops.
const STOP_US: u64 = 200_000;
/// How often a stopped track says that it is there. A server starts a stream with the tracks it has heard of (MediaMTX
/// waits 2 s for them), and one that was silent then would stay away for good.
const SIGN_US: u64 = 400_000;
/// A packet that is not full this long after its end is filled with silence, so that the receiver does not invent sound.
const LATE_US: u64 = 60_000;
/// Blocks follow each other exactly; less than this between two is rounding.
const EXACT_US: u64 = 1_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    /// When its first sample plays, on the clock of the blocks.
    pub time_us: u64,
    pub data: Vec<u8>,
    /// The first one after silence.
    pub starts: bool,
}

pub struct Packets {
    encoder: OpusEncoder,
    /// Samples that do not fill a packet yet.
    waiting: Vec<i16>,
    /// The time of the first waiting sample; `None` while the track is stopped.
    position: Option<u64>,
    /// Where the last block ended.
    heard: u64,
    /// Where the last packet ended.
    sent: u64,
    /// When a stopped track sends its next silent packet: the first one at once.
    sign: u64,
    starts: bool,
}

/// Frames that play in `time_us`.
fn frames(time_us: u64) -> usize {
    (time_us * u64::from(RATE) / 1_000_000) as usize
}

fn length(samples: usize) -> u64 {
    (samples / CHANNELS) as u64 * 1_000_000 / u64::from(RATE)
}

fn failed(error: opus_pure::Error) -> String {
    format!("the sound could not be encoded: {error}")
}

impl Packets {
    pub fn new() -> Result<Packets, String> {
        let mut encoder =
            OpusEncoder::new(RATE as i32, CHANNELS, Application::Audio).map_err(failed)?;
        encoder.bitrate_bps = BITRATE;
        encoder.rate_control = RateControl::ConstrainedVbr;
        Ok(Packets {
            encoder,
            waiting: Vec::with_capacity(2 * FRAMES * CHANNELS),
            position: None,
            heard: 0,
            sent: 0,
            sign: 0,
            starts: false,
        })
    }

    /// The packets that are full with `block`.
    pub fn push(&mut self, block: &Block) -> Result<Vec<Packet>, String> {
        let mut samples = &block.samples[..];
        let end = self.position.map(|time| time + length(self.waiting.len()));
        match end {
            Some(end) if block.time_us < end + STOP_US => {
                if block.time_us > end + EXACT_US {
                    let hole = frames(block.time_us - end) * CHANNELS;
                    self.waiting.resize(self.waiting.len() + hole, 0);
                } else if end > block.time_us + EXACT_US {
                    // Silence was sent in its place.
                    let late = frames(end - block.time_us) * CHANNELS;
                    samples = samples.get(late..).unwrap_or_default();
                }
            }
            _ => {
                self.waiting.clear();
                self.encoder.reset_state().map_err(failed)?;
                // A silent packet may have taken its first samples' place.
                let start = block.time_us.max(self.sent);
                let taken = frames(start - block.time_us) * CHANNELS;
                samples = samples.get(taken..).unwrap_or_default();
                (self.position, self.starts) = (Some(start), true);
            }
        }
        self.waiting.extend(samples);
        self.heard = self.heard.max(block.time_us + length(block.samples.len()));
        let mut packets = Vec::new();
        while self.waiting.len() >= FRAMES * CHANNELS {
            packets.extend(self.packet()?);
        }
        Ok(packets)
    }

    /// When [`Packets::silence`] is to be called at the latest.
    pub fn due(&self) -> u64 {
        let playing = self.position.map(|time| time + PACKET_US + LATE_US);
        playing.unwrap_or(self.sign)
    }

    /// The silent packets that are due at `now` because no block came; one every [`SIGN_US`] once the track stopped.
    pub fn silence(&mut self, now: u64) -> Result<Vec<Packet>, String> {
        let mut packets = Vec::new();
        while self.due() <= now {
            let stopped = self.position.is_none();
            // As late as the others, so that a block that is on its way finds its place.
            let time = now.saturating_sub(PACKET_US + LATE_US).max(self.sent);
            self.position.get_or_insert(time);
            self.waiting.resize(FRAMES * CHANNELS, 0);
            packets.extend(self.packet()?);
            if stopped || self.sent >= self.heard + STOP_US {
                self.position = None;
                self.sign = now + SIGN_US;
            }
        }
        Ok(packets)
    }

    /// Encodes the first 20 ms of what waits.
    fn packet(&mut self) -> Result<Option<Packet>, String> {
        let Some(time_us) = self.position else {
            return Ok(None);
        };
        let mut data = vec![0; MAX_PACKET_BYTES];
        // Whatever goes wrong in the library costs the sound, not the stream: its caller drops the encoder.
        let (encoder, waiting) = (&mut self.encoder, &self.waiting);
        let encode = AssertUnwindSafe(|| encoder.encode_s16(waiting, FRAMES, &mut data));
        let size = catch_unwind(encode)
            .map_err(|_| "the sound encoder stopped with an error of its own")?
            .map_err(failed)?;
        data.truncate(size);
        self.waiting.drain(..FRAMES * CHANNELS);
        self.sent = time_us + PACKET_US;
        self.position = Some(self.sent);
        Ok(Some(Packet {
            time_us,
            data,
            starts: std::mem::take(&mut self.starts),
        }))
    }
}

#[cfg(test)]
#[path = "packets_tests.rs"]
mod tests;
