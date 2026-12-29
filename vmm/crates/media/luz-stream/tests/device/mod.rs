// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A device without Android: a frame ring with grey pictures, and a muted sound service that is played into as crosvm does.

use std::f32::consts::TAU;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use luz_frames::FrameWriter;
use luz_platform::pipe::{PipeStream, PipeWriter};
use luz_platform::shared::monotonic_us;
use luz_sound::{Sound, Volume};

pub const WAIT: Duration = Duration::from_secs(5);
const TONE: f32 = 1_000.0;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

pub struct Device {
    pub ring: String,
    pub sound: Sound,
    frames: FrameWriter,
    shown: u8,
    crosvm: PipeWriter,
    folder: PathBuf,
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Device {
    pub fn with(name: &str) -> Device {
        let id = format!("luz-stream-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(&id);
        std::fs::create_dir_all(&folder).expect("the test folder");
        let muted = Volume {
            percent: 100,
            muted: true,
        };
        muted.store(&folder).expect("the volume");
        let pipe = format!(r"\\.\pipe\{id}");
        let sound = Sound::serve(&pipe, "Test", &folder, Arc::new(|_| {}), Arc::new(|_| {}));
        let crosvm = PipeStream::connect(&pipe, WAIT).and_then(PipeStream::split);
        let ring = format!(r"Local\{id}");
        Device {
            frames: FrameWriter::create(&ring, WIDTH, HEIGHT).expect("a ring"),
            ring,
            sound: sound.expect("a sound service"),
            shown: 0,
            crosvm: crosvm.expect("connects").1,
            folder,
        }
    }

    /// Shows another picture; returns when.
    pub fn show(&mut self) -> u64 {
        self.shown = self.shown.wrapping_add(40);
        let pixels = vec![self.shown; (WIDTH * HEIGHT * 4) as usize];
        self.frames.publish(&pixels, WIDTH * 4).expect("a frame");
        monotonic_us()
    }

    /// Plays a tone in periods of 10 ms by the clock of this computer; returns when it began.
    pub fn play(&mut self, time: Duration) -> u64 {
        let (started, started_us) = (Instant::now(), monotonic_us());
        for period in 0..time.as_millis() as u32 / 10 {
            let due = Duration::from_millis(10) * period;
            thread::sleep(due.saturating_sub(started.elapsed()));
            let mut packet = b"LZS1".to_vec();
            packet.extend([1, 2, 0, 0]);
            packet.extend(48_000u32.to_le_bytes());
            packet.extend(1_920u32.to_le_bytes());
            for n in period * 480..(period + 1) * 480 {
                let value = f32::sin(TAU * TONE * n as f32 / 48_000.0) * 10_000.0;
                packet.extend((value as i16).to_le_bytes().repeat(2));
            }
            self.crosvm.write_all(&packet).expect("the service reads");
        }
        started_us
    }

    fn until_listening(&self, count: usize) {
        let end = Instant::now() + WAIT;
        while self.sound.listening() != count {
            assert!(Instant::now() < end, "{count} should listen");
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn until_heard(&self) {
        self.until_listening(1);
    }

    pub fn until_alone(&self) {
        self.until_listening(0);
    }
}

/// How much of `samples` (left and right in turn) is the tone, 0 to 1.
pub fn share_of_tone(samples: &[f32]) -> f32 {
    let (mut sin, mut cos, mut all) = (0.0, 0.0, 0.0);
    for (n, frame) in samples.as_chunks::<2>().0.iter().enumerate() {
        let (s, c) = f32::sin_cos(TAU * TONE * (n % 48) as f32 / 48_000.0);
        sin += frame[0] * s;
        cos += frame[0] * c;
        all += frame[0] * frame[0];
    }
    2.0 * (sin * sin + cos * cos) / (all * (samples.len() / 2) as f32)
}
