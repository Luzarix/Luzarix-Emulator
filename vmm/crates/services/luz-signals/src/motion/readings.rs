// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the sensors of the body read: specific force, rates, the field, pressure, light.

use super::geometry::{G, Vector, magnetic_field, pressure_hpa, to_device};
use super::{MotionModel, MotionStatus};

fn round_to(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (value * scale).round() / scale
}

impl MotionModel {
    fn noisy(&mut self, values: Vector, sigma: f64, bias: [f64; 3]) -> Vector {
        [0, 1, 2].map(|i| values[i] + bias[i] + self.rng.gauss(0.0, sigma))
    }

    /// Specific force in the device frame, m/s² (at rest: +g along world up).
    pub fn accelerometer(&mut self) -> Vector {
        let world = [self.linear[0], self.linear[1], self.linear[2] + G];
        let (sigma, bias) = (self.cal.accel_noise, self.cal.accel_bias);
        self.noisy(to_device(self.q, world), sigma, bias)
    }

    /// Body rates, rad/s.
    pub fn gyroscope(&mut self) -> Vector {
        let (sigma, bias) = (self.cal.gyro_noise, self.cal.gyro_bias);
        self.noisy(self.omega, sigma, bias)
    }

    /// The place's field in the device frame, µT.
    pub fn magnetometer(&mut self, latitude: f64) -> Vector {
        let (sigma, bias) = (self.cal.mag_noise, self.cal.mag_bias);
        self.noisy(to_device(self.q, magnetic_field(latitude)), sigma, bias)
    }

    /// Air pressure at `altitude_m` with a slow daily weather swing, hPa.
    pub fn pressure(&mut self, altitude_m: f64) -> f64 {
        let weather = 4.0
            * (2.0 * std::f64::consts::PI * self.t / 86400.0 + (self.cal.seed % 7) as f64).sin();
        pressure_hpa(altitude_m) + weather + self.rng.gauss(0.0, 0.012)
    }

    /// Indoor light by local time: daylight, lamps in the evening, dark at night.
    pub fn light(&mut self, hour: u32, minute: u32) -> f64 {
        let hour = f64::from(hour) + f64::from(minute) / 60.0;
        let base = if (8.0..18.0).contains(&hour) {
            320.0 + 120.0 * (std::f64::consts::PI * (hour - 8.0) / 10.0).sin()
        } else if (18.0..23.0).contains(&hour) || (6.0..8.0).contains(&hour) {
            110.0
        } else {
            4.0
        };
        let value = base * (1.0 + 0.04 * (self.t / 7.0).sin()) + self.rng.gauss(0.0, base * 0.01);
        value.max(0.0)
    }

    /// The body as `sensor.model.status` reports it.
    pub fn describe(&self, speed_mps: f64) -> MotionStatus {
        let gravity = to_device(self.q, [0.0, 0.0, G]);
        MotionStatus {
            model: self.model,
            active: self.active(speed_mps),
            heading_deg: round_to(self.heading, 1),
            gravity: gravity.map(|v| round_to(v, 2)),
            steps: self.steps,
            at_ear: self.near(speed_mps),
        }
    }
}
