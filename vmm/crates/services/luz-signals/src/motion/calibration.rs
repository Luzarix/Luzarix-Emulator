// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The per-device sensor character (kept in `sensors.json` as `calibration`) and the correlated noise of
//! the models.

use serde::{Deserialize, Serialize};

use crate::random::{Rng, os_u64};

/// Per-device sensor character: noise, residual bias, preferred hand pose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    pub accel_noise: f64,
    pub gyro_noise: f64,
    pub mag_noise: f64,
    pub accel_bias: [f64; 3],
    pub gyro_bias: [f64; 3],
    pub mag_bias: [f64; 3],
    pub hand_pitch: f64,
    pub hand_roll: f64,
    pub tremor_hz: f64,
    pub step_hz: f64,
    pub heading: f64,
    /// Seed of the device's sensor noise, below 2^30.
    #[serde(default = "random_seed")]
    pub seed: u64,
    /// The phone at the ear: tilted in the screen plane from the ear down to the mouth; the sign is the side.
    #[serde(default = "random_ear_tilt")]
    pub ear_tilt: f64,
}

fn random_seed() -> u64 {
    os_u64() % (1 << 30)
}

fn random_ear_tilt() -> f64 {
    let mut rng = Rng::from_os();
    let side = if rng.below(2) == 0 { -1.0 } else { 1.0 };
    side * rng.uniform(30.0, 50.0)
}

impl Calibration {
    /// A random character within the ranges of real phones.
    pub fn random() -> Calibration {
        let mut rng = Rng::from_os();
        let mut u = |low: f64, high: f64| rng.uniform(low, high);
        Calibration {
            accel_noise: u(0.012, 0.03),
            gyro_noise: u(0.0008, 0.002),
            mag_noise: u(0.25, 0.5),
            accel_bias: [u(-0.04, 0.04), u(-0.04, 0.04), u(-0.04, 0.04)],
            gyro_bias: [u(-0.0015, 0.0015), u(-0.0015, 0.0015), u(-0.0015, 0.0015)],
            mag_bias: [u(-0.8, 0.8), u(-0.8, 0.8), u(-0.8, 0.8)],
            hand_pitch: u(35.0, 60.0),
            hand_roll: u(-6.0, 6.0),
            tremor_hz: u(8.0, 11.0),
            step_hz: u(1.65, 2.0),
            heading: u(0.0, 360.0),
            seed: random_seed(),
            ear_tilt: random_ear_tilt(),
        }
    }
}

/// Ornstein-Uhlenbeck noise: mean 0, `sigma`, correlation time `tau` seconds.
#[derive(Debug, Clone)]
pub struct Ou {
    sigma: f64,
    tau: f64,
    /// The current value.
    pub value: f64,
}

impl Ou {
    pub fn new(sigma: f64, tau: f64) -> Ou {
        Ou {
            sigma,
            tau,
            value: 0.0,
        }
    }

    /// Advances by `dt` seconds and returns the value.
    pub fn step(&mut self, dt: f64, rng: &mut Rng) -> f64 {
        let a = (-dt / self.tau).exp();
        self.value = a * self.value + self.sigma * (1.0 - a * a).sqrt() * rng.gauss(0.0, 1.0);
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stored_shape_round_trips_and_old_files_get_a_seed() {
        let cal = Calibration::random();
        let text = serde_json::to_string(&cal).unwrap();
        let back: Calibration = serde_json::from_str(&text).unwrap();
        assert_eq!(back.seed, cal.seed);
        assert!((back.mag_bias[2] - cal.mag_bias[2]).abs() < 1e-12);
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let object = value.as_object_mut().unwrap();
        object.remove("seed");
        object.remove("ear_tilt");
        let old: Calibration = serde_json::from_value(value).unwrap();
        assert!(old.seed < (1 << 30) && (30.0..=50.0).contains(&old.ear_tilt.abs()));
    }
}
