// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The blocks of `audio.listen` (ADR 0043, `docs/lvmp.md`): 10 ms of what Android plays with the time it plays at, on the
//! clock of the frame ring. One block is `u64` microseconds, `u32` bytes, then `i16` samples, all little-endian.

use crate::format::Frame;

/// Frames per second, whatever rate Android plays at.
pub const RATE: u32 = 48_000;
/// Left and right.
pub const CHANNELS: u8 = 2;
pub const BLOCK_FRAMES: u32 = 480;
/// Bytes before the samples of a block.
pub const HEADER: usize = 12;
/// Bytes of a block's samples.
pub const SAMPLES: usize = BLOCK_FRAMES as usize * CHANNELS as usize * 2;

/// Nothing came for this long: a pause, and the time starts anew. Periods that come late for less than that, because this
/// computer is busy, belong where the last one ended.
const PAUSE_US: i64 = 200_000;
/// The time is put right when it is off by more than this: at once when the sound is ahead of the clock ...
const OFF_US: i64 = 30_000;
/// ... and when it is behind, after even the least late period of this long was.
const LOOK_US: u64 = 500_000;

/// Cuts what comes in periods of any size and rate into blocks. Between two pauses their times follow each other exactly,
/// and they never go back.
#[derive(Default)]
pub struct Blocks {
    frames: Vec<Frame>,
    /// The time of the first frame since the last pause, and the frames given out since.
    started: Option<u64>,
    given: u64,
    /// The least late period since `looked`, in microseconds.
    least: Option<i64>,
    looked: u64,
    /// Frames to leave out, because the time is ahead.
    skip: usize,
    /// Between the last frame of the period before and the first of the next one, for another rate than ours.
    before: Frame,
    position: f64,
    rate: u32,
}

impl Blocks {
    /// The blocks that are complete with `frames`, which came at `now` (microseconds).
    pub fn push(&mut self, rate: u32, frames: &[Frame], now: u64) -> Vec<Vec<u8>> {
        let Some(first) = frames.first() else {
            return Vec::new();
        };
        let expected = self.time_after(self.given + self.frames.len() as u64);
        let late = expected.map(|time| now as i64 - time as i64);
        match late.filter(|late| *late <= PAUSE_US && self.rate == rate) {
            Some(late) => self.keep_time(late, now),
            None => {
                *self = Blocks {
                    started: Some(now.max(expected.unwrap_or(0))),
                    looked: now,
                    before: *first,
                    rate,
                    ..Blocks::default()
                }
            }
        }
        let whole = self.frames.len();
        self.convert(frames);
        let skip = self.skip.min(self.frames.len() - whole);
        self.frames.drain(whole..whole + skip);
        self.skip -= skip;
        let mut blocks = Vec::new();
        while self.frames.len() >= BLOCK_FRAMES as usize {
            let time = self.time_after(self.given).unwrap_or(now);
            blocks.push(block(time, &self.frames[..BLOCK_FRAMES as usize]));
            self.frames.drain(..BLOCK_FRAMES as usize);
            self.given += u64::from(BLOCK_FRAMES);
        }
        blocks
    }

    /// Frames left out, or silence, bring the sound back to its time.
    fn keep_time(&mut self, late: i64, now: u64) {
        let off = (late.unsigned_abs() * u64::from(RATE) / 1_000_000) as usize;
        if late < -OFF_US {
            // The period before a burst was the late one.
            (self.skip, self.looked, self.least) = (off, now, None);
            return;
        }
        let least = self.least.map_or(late, |least| least.min(late));
        self.least = Some(least);
        if now.saturating_sub(self.looked) < LOOK_US {
            return;
        }
        (self.looked, self.least) = (now, None);
        if least > OFF_US {
            self.frames.resize(self.frames.len() + off, [0.0; 2]);
        }
    }

    fn time_after(&self, frames: u64) -> Option<u64> {
        Some(self.started? + frames * 1_000_000 / u64::from(RATE))
    }

    /// Appends `frames` at our rate: the values between two frames lie on the line between them.
    fn convert(&mut self, frames: &[Frame]) {
        if self.rate == RATE {
            self.frames.extend(frames);
            return;
        }
        let step = f64::from(self.rate) / f64::from(RATE);
        while self.position < frames.len() as f64 {
            let (index, part) = (self.position as usize, self.position.fract() as f32);
            let a = index.checked_sub(1).map_or(self.before, |i| frames[i]);
            let b = frames[index];
            self.frames
                .push([a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]);
            self.position += step;
        }
        self.position -= frames.len() as f64;
        self.before = frames[frames.len() - 1];
    }
}

fn block(time: u64, frames: &[Frame]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + SAMPLES);
    out.extend(time.to_le_bytes());
    out.extend((SAMPLES as u32).to_le_bytes());
    for value in frames.as_flattened() {
        // `as` keeps the largest value of the type for what is over it.
        out.extend(((value * 32_768.0).round() as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(block: &[u8]) -> u64 {
        u64::from_le_bytes(block[..8].try_into().expect("a time"))
    }

    fn sample(block: &[u8], index: usize) -> i16 {
        let at = HEADER + 2 * index;
        i16::from_le_bytes([block[at], block[at + 1]])
    }

    #[test]
    fn periods_of_any_size_become_blocks_on_one_line_of_time() {
        let mut blocks = Blocks::default();
        let mut all = Vec::new();
        // Periods of 21.3 ms; every eighth is 150 ms late, and those after it come at once until they caught up.
        for n in 0..30u64 {
            let period = vec![[0.5, -0.25]; 1_024];
            let late = [0, 2, 1, 150, 129, 108, 86, 65][n as usize % 8] * 1_000;
            all.extend(blocks.push(RATE, &period, 1_000_000 + n * 21_333 + late));
        }
        assert_eq!(all.len(), 30 * 1_024 / 480);
        for (n, block) in all.iter().enumerate() {
            assert_eq!(block.len(), HEADER + SAMPLES);
            assert_eq!(block[8..12], (SAMPLES as u32).to_le_bytes());
            assert_eq!(time(block), 1_000_000 + n as u64 * 10_000);
            assert_eq!((sample(block, 0), sample(block, 1)), (16_384, -8_192));
        }
    }

    #[test]
    fn after_a_pause_the_time_starts_anew_and_the_rest_before_it_is_gone() {
        let mut blocks = Blocks::default();
        assert_eq!(blocks.push(RATE, &[[0.1; 2]; 700], 5_000).len(), 1);
        assert!(blocks.push(RATE, &[], 6_000).is_empty());
        let after = blocks.push(RATE, &[[1.0; 2]; 480], 900_000);
        assert_eq!((after.len(), time(&after[0])), (1, 900_000));
        assert_eq!(
            (sample(&after[0], 0), sample(&after[0], 959)),
            (32_767, 32_767)
        );
    }

    /// Plays 3 s in periods of 10 ms that come `off` microseconds away from their time after the first one; returns how
    /// far the last block is away from the time it was played, and how many of its samples were silence.
    fn off_after_a_while(off: i64) -> (i64, usize, usize) {
        let (mut blocks, mut all) = (Blocks::default(), Vec::new());
        let mut now = 0;
        for n in 0..300i64 {
            now = 1_000_000 + n * 10_000 + if n > 0 { off } else { 0 };
            all.extend(blocks.push(RATE, &[[0.5; 2]; 480], now as u64));
        }
        for pair in all.windows(2) {
            assert_eq!(time(&pair[1]) - time(&pair[0]), 10_000);
        }
        let silent = all
            .iter()
            .flat_map(|block| (0..960).map(|i| sample(block, i)));
        let silent = silent.filter(|sample| *sample == 0).count() / 960;
        (
            now - time(all.last().expect("blocks")) as i64,
            silent,
            all.len(),
        )
    }

    #[test]
    fn a_time_that_is_off_is_put_right() {
        assert_eq!(off_after_a_while(20_000), (20_000, 0, 300));
        assert_eq!(off_after_a_while(100_000), (0, 10, 310));
        assert_eq!(off_after_a_while(-100_000), (0, 0, 290));
    }

    #[test]
    fn a_burst_after_a_late_period_does_not_run_ahead() {
        let (mut blocks, mut all) = (Blocks::default(), Vec::new());
        // The first period comes 400 ms late and 40 others with it; then they come in time.
        for n in 0..140u64 {
            let now = 5_400_000 + n.saturating_sub(40) * 10_000;
            for block in blocks.push(RATE, &[[0.5; 2]; 480], now) {
                assert!(time(&block) < now + 45_000, "{n}: {} {now}", time(&block));
                all.push(time(&block));
            }
        }
        assert!(all.windows(2).all(|pair| pair[1] - pair[0] == 10_000));
        assert_eq!((all.len(), all[0]), (100, 5_400_000));
    }

    #[test]
    fn another_rate_becomes_ours_without_a_seam() {
        let (mut blocks, mut all) = (Blocks::default(), Vec::new());
        // One second of a slow rise at 44.1 kHz, in periods of 10 ms.
        for n in 0..100usize {
            let value = |i: usize| (n * 441 + i) as f32 / 44_100.0;
            let period: Vec<Frame> = (0..441).map(|i| [value(i), -value(i)]).collect();
            all.extend(blocks.push(44_100, &period, 70 + n as u64 * 10_000));
        }
        assert!((99..=100).contains(&all.len()), "{}", all.len());
        let mut last = -1;
        for block in &all {
            for index in 0..480 {
                let now = i32::from(sample(block, 2 * index));
                assert!((0..=2).contains(&(now - last)), "{last} {now}");
                last = now;
            }
        }
        assert_eq!(time(&all[98]), 70 + 980_000);
    }
}
