// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Random numbers of the models: a seeded generator (xoshiro256++) for reproducible sensor streams, and
//! seeds and identifiers from the OS.

/// A seeded generator; the same seed gives the same stream.
#[derive(Debug, Clone)]
pub struct Rng {
    state: [u64; 4],
    spare: Option<f64>,
}

impl Rng {
    /// A generator from `seed` (expanded by SplitMix64).
    pub fn seeded(seed: u64) -> Rng {
        let mut mix = seed;
        let mut state = [0u64; 4];
        for word in &mut state {
            mix = mix.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = mix;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *word = z ^ (z >> 31);
        }
        Rng { state, spare: None }
    }

    /// A generator seeded by the OS.
    pub fn from_os() -> Rng {
        Rng::seeded(os_u64())
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        let s = &mut self.state;
        let result = s[0].wrapping_add(s[3]).rotate_left(23).wrapping_add(s[0]);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        result
    }

    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in `[low, high]`.
    pub fn uniform(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// Normal with `mean` and standard deviation `sigma` (Box-Muller, the pair's second value kept).
    pub fn gauss(&mut self, mean: f64, sigma: f64) -> f64 {
        if let Some(value) = self.spare.take() {
            return mean + sigma * value;
        }
        let u1 = 1.0 - self.unit();
        let u2 = self.unit();
        let radius = (-2.0 * u1.ln()).sqrt();
        let angle = 2.0 * std::f64::consts::PI * u2;
        self.spare = Some(radius * angle.sin());
        mean + sigma * radius * angle.cos()
    }

    /// Uniform in `0..count` (0 when `count` is 0).
    pub fn below(&mut self, count: u64) -> u64 {
        if count == 0 {
            return 0;
        }
        self.next_u64() % count
    }

    /// Uniform integer in `[low, high]`.
    pub fn range(&mut self, low: i64, high: i64) -> i64 {
        if high <= low {
            return low;
        }
        low + self.below((high - low + 1) as u64) as i64
    }

    /// One element of `items` (`None` when empty).
    pub fn choose<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        items.get(self.below(items.len() as u64) as usize)
    }
}

/// 64 random bits from the OS (time-based when the OS source fails).
pub fn os_u64() -> u64 {
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_ok() {
        return u64::from_le_bytes(bytes);
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    nanos ^ 0x5DEE_CE66_D1A4_F87D
}

/// `count` random decimal digits from the OS.
pub fn digits(count: usize) -> String {
    let mut rng = Rng::from_os();
    (0..count)
        .map(|_| char::from(b'0' + rng.below(10) as u8))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_repeats_its_stream() {
        let mut a = Rng::seeded(42);
        let mut b = Rng::seeded(42);
        assert_eq!(a.next_u64(), b.next_u64());
        assert_ne!(Rng::seeded(1).next_u64(), Rng::seeded(2).next_u64());
    }

    #[test]
    fn gauss_has_its_mean_and_sigma() {
        let mut rng = Rng::seeded(7);
        let values: Vec<f64> = (0..20_000).map(|_| rng.gauss(1.0, 2.0)).collect();
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64;
        assert!((mean - 1.0).abs() < 0.05 && (var.sqrt() - 2.0).abs() < 0.05);
    }

    #[test]
    fn ranges_stay_inside() {
        let mut rng = Rng::seeded(3);
        for _ in 0..1000 {
            let v = rng.range(60, 85);
            assert!((60..=85).contains(&v));
            let u = rng.uniform(-0.03, 0.03);
            assert!((-0.03..=0.03).contains(&u));
        }
        assert_eq!(digits(15).len(), 15);
    }
}
