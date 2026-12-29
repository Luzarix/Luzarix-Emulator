// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a running stream reports: frames sent, and how long the last frames took from their publication in the ring
//! to WebRTC (`StreamInfo.latency`, lea/1 1.7).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// How many of the last frames the latency covers.
pub const LATENCY_WINDOW: usize = 64;

#[derive(Default)]
pub struct Stats {
    frames: AtomicU64,
    latency: Mutex<Window>,
}

#[derive(Default)]
struct Window {
    samples: Vec<u32>,
    next: usize,
}

impl Stats {
    /// A frame left: `latency_us` from its publication to the hand-over to WebRTC.
    pub fn sent(&self, latency_us: u64) {
        self.frames.fetch_add(1, Ordering::Relaxed);
        let Ok(mut window) = self.latency.lock() else {
            return;
        };
        let sample = u32::try_from(latency_us).unwrap_or(u32::MAX);
        if window.samples.len() < LATENCY_WINDOW {
            window.samples.push(sample);
        } else {
            let at = window.next;
            window.samples[at] = sample;
        }
        window.next = (window.next + 1) % LATENCY_WINDOW;
    }

    /// A frame left whose latency is not a measure of the stream (the same frame again for a key frame).
    pub fn sent_again(&self) {
        self.frames.fetch_add(1, Ordering::Relaxed);
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    /// (median, 95th percentile, frames covered) in microseconds; `None` before the first frame.
    pub fn latency(&self) -> Option<(u32, u32, u32)> {
        let mut samples = self.latency.lock().ok()?.samples.clone();
        if samples.is_empty() {
            return None;
        }
        samples.sort_unstable();
        let at = |share: usize| samples[((samples.len() - 1) * share).div_ceil(100)];
        Some((at(50), at(95), samples.len() as u32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_covers_the_last_frames() {
        let stats = Stats::default();
        assert_eq!(stats.latency(), None);
        for latency in 1..=100u64 {
            stats.sent(latency * 1000);
        }
        stats.sent_again();
        assert_eq!(stats.frames(), 101);
        // The window holds frames 37..=100.
        let (p50, p95, frames) = stats.latency().unwrap();
        assert_eq!(frames, LATENCY_WINDOW as u32);
        assert_eq!(p50, 69_000);
        assert_eq!(p95, 97_000);
    }

    #[test]
    fn one_frame_is_its_own_figure() {
        let stats = Stats::default();
        stats.sent(12_345);
        assert_eq!(stats.latency(), Some((12_345, 12_345, 1)));
    }
}
