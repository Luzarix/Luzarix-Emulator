// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Between two clocks: the device gives (or takes) sound by the computer's clock, the sound card by its own. The queue holds
//! a little sound and plays it slightly faster or slower to keep that amount, which nobody hears.

use std::collections::VecDeque;

use crate::format::Frame;

/// What waits in the queue in the middle, and at most.
const TARGET_MS: u32 = 40;
const LIMIT: usize = 4;
/// The largest change of the speed.
const BEND: f32 = 0.005;
/// How fast the measured amount follows the real one.
const SMOOTH: f32 = 0.05;

pub struct Queue {
    frames: VecDeque<Frame>,
    target: usize,
    /// The amount, without the steps of single packets.
    level: f32,
    /// Between `frames[0]` and `frames[1]`.
    position: f32,
    /// Enough waited once; until it runs dry.
    flowing: bool,
}

impl Queue {
    pub fn new(rate: u32) -> Queue {
        Queue {
            frames: VecDeque::new(),
            target: (rate * TARGET_MS / 1000) as usize,
            level: 0.0,
            position: 0.0,
            flowing: false,
        }
    }

    pub fn push(&mut self, frames: &[Frame]) {
        // Two packets always fit in.
        self.target = self.target.max(2 * frames.len());
        self.frames.extend(frames);
        if self.frames.len() > LIMIT * self.target {
            let excess = self.frames.len() - self.target;
            self.frames.drain(..excess);
            self.level = self.target as f32;
        }
    }

    /// The next frame at the speed that keeps the amount; silence while there is not enough.
    fn next(&mut self, speed: f32) -> Frame {
        let (Some(a), Some(b)) = (self.frames.front(), self.frames.get(1)) else {
            self.flowing = false;
            return [0.0; 2];
        };
        let at = self.position;
        let frame = [a[0] + (b[0] - a[0]) * at, a[1] + (b[1] - a[1]) * at];
        self.position += speed;
        while self.position >= 1.0 {
            self.position -= 1.0;
            self.frames.pop_front();
        }
        frame
    }

    /// Takes as many frames as `out` has.
    pub fn pull(&mut self, out: &mut [Frame]) {
        if !self.flowing {
            if self.frames.len() < self.target {
                out.fill([0.0; 2]);
                return;
            }
            self.flowing = true;
            self.position = 0.0;
            self.level = self.frames.len() as f32;
        }
        self.level += (self.frames.len() as f32 - self.level) * SMOOTH;
        let away = self.level / self.target as f32 - 1.0;
        // A tenth off is nothing to correct: at the plain speed every frame is as it was.
        let speed = if away.abs() < 0.1 {
            self.position = 0.0;
            1.0
        } else {
            1.0 + (away * BEND).clamp(-BEND, BEND)
        };
        for frame in out {
            *frame = self.next(speed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn packet(value: f32) -> Vec<Frame> {
        vec![[value, -value]; 480]
    }

    #[test]
    fn it_waits_until_it_has_enough_and_then_gives_every_frame() {
        let mut queue = Queue::new(RATE);
        let mut out = vec![[9.0; 2]; 480];
        queue.push(&packet(0.5));
        queue.pull(&mut out);
        assert_eq!(out[0], [0.0; 2]);
        for _ in 0..3 {
            queue.push(&packet(0.5));
        }
        queue.pull(&mut out);
        assert!(out.iter().all(|frame| *frame == [0.5, -0.5]));
        assert_eq!(queue.frames.len(), 3 * 480);
    }

    #[test]
    fn it_keeps_its_amount_between_two_clocks() {
        // The card is 0.2 % faster than the device, then 0.2 % slower: for a minute.
        for step in [481, 479] {
            let mut queue = Queue::new(RATE);
            let (mut out, mut dry) = (vec![[0.0; 2]; step], 0);
            for _ in 0..4 {
                queue.push(&packet(0.5));
            }
            for _ in 0..6_000 {
                queue.pull(&mut out);
                dry += usize::from(!queue.flowing);
                queue.push(&packet(0.5));
            }
            assert_eq!(dry, 0, "{step}");
            let held = queue.frames.len();
            assert!((960..=3_840).contains(&held), "{step}: {held}");
        }
    }

    #[test]
    fn a_stop_of_the_reader_does_not_leave_a_delay() {
        let mut queue = Queue::new(RATE);
        for _ in 0..100 {
            queue.push(&packet(0.1));
        }
        assert!(queue.frames.len() <= LIMIT * queue.target);
        let mut out = vec![[0.0; 2]; 10 * 480 * LIMIT];
        queue.pull(&mut out);
        assert!(!queue.flowing && out.last() == Some(&[0.0; 2]));
    }
}
