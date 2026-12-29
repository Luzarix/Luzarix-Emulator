// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The small random source of human timing (xorshift64*, seeded from the system).

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) struct Random(Mutex<u64>);

impl Random {
    pub(crate) fn new() -> Random {
        let mut seed = [0u8; 8];
        if getrandom::fill(&mut seed).is_err() {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(1, |t| t.as_nanos());
            seed = (nanos as u64).to_le_bytes();
        }
        Random::seeded(u64::from_le_bytes(seed))
    }

    pub(crate) fn seeded(seed: u64) -> Random {
        Random(Mutex::new(seed | 1))
    }

    fn next(&self) -> u64 {
        let mut state = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *state ^= *state >> 12;
        *state ^= *state << 25;
        *state ^= *state >> 27;
        state.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number in `[0, 1)`.
    pub(crate) fn unit(&self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A number in `[low, high]` (Python's `random.uniform`).
    pub(crate) fn uniform(&self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// An integer in `[low, high]`, both included (Python's `random.randint`).
    pub(crate) fn int(&self, low: i32, high: i32) -> i32 {
        let span = u64::try_from(i64::from(high) - i64::from(low) + 1).unwrap_or(1);
        let offset = i64::try_from(self.next() % span).unwrap_or(0);
        i32::try_from(i64::from(low) + offset).unwrap_or(low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_stay_in_their_ranges() {
        let random = Random::seeded(42);
        for _ in 0..1000 {
            let n = random.int(-2, 2);
            assert!((-2..=2).contains(&n));
            let x = random.uniform(0.35, 0.6);
            assert!((0.35..=0.6).contains(&x));
        }
        assert!(Random::new().int(1, 65000) >= 1);
    }
}
