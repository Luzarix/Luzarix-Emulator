// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Motion models of the board's sensors (stage A5): one body pose, every sensor derived from it.
//!
//! The device's attitude is a quaternion (device frame → East-North-Up world), driven by body angular
//! velocity and integrated each tick, so the gyroscope always agrees with how the accelerometer and the
//! magnetometer turn. Models: `table`, `hand`, `walk`, `drive`, `auto` (follows the GNSS fix).
//! During a call (`at_ear`) a phone in the hand is raised to the ear; once there the proximity sensor
//! reads near and the light sensor is covered. On a table or in a car holder nothing changes.
//!
//! Device conventions (Android): x right, y top of the screen, z out of the screen; the accelerometer
//! reads specific force, the magnetometer the field of the place, the barometer the pressure at the
//! fix's altitude.

mod calibration;
pub mod geometry;
mod model;
mod readings;
#[cfg(test)]
mod tests;

pub use calibration::{Calibration, Ou};
pub use geometry::{G, Quaternion, Vector, magnetic_field, pose, pressure_hpa, to_device};
pub use model::{MODELS, Model, MotionStatus};

use crate::random::Rng;
use geometry::{angle_deg, ear_pose, error_rates, q_axis, q_mul, q_norm, rotate};

/// The ear pose this close (degrees): the head covers the sensors.
pub const NEAR_WITHIN_DEG: f64 = 25.0;

/// Advances the body and reads its sensors; the caller serialises access.
#[derive(Debug, Clone)]
pub struct MotionModel {
    pub cal: Calibration,
    pub rng: Rng,
    pub model: Model,
    /// Attitude, device → world.
    pub q: Quaternion,
    /// Body rates, rad/s.
    pub omega: Vector,
    /// World linear acceleration, m/s².
    pub linear: Vector,
    /// Model time, s.
    pub t: f64,
    pub heading: f64,
    pub steps: u64,
    /// In a call: the hand raises the phone to the ear.
    pub at_ear: bool,
    drift: [Ou; 3],
    jitter: [Ou; 3],
    road: [Ou; 3],
    surge: Ou,
    turn: Ou,
    yaw: f64,
    tremor_phase: [f64; 3],
    step_phase: f64,
    ear_error: f64,
}

impl MotionModel {
    pub fn new(calibration: Calibration, model: Model) -> MotionModel {
        let mut rng = Rng::seeded(calibration.seed);
        let tremor_phase = [0; 3].map(|_| rng.uniform(0.0, 2.0 * std::f64::consts::PI));
        MotionModel {
            q: pose(
                calibration.heading,
                calibration.hand_pitch,
                calibration.hand_roll,
            ),
            heading: calibration.heading,
            cal: calibration,
            rng,
            model,
            omega: [0.0; 3],
            linear: [0.0; 3],
            t: 0.0,
            steps: 0,
            at_ear: false,
            drift: [0; 3].map(|_| Ou::new(0.035, 1.5)),
            jitter: [0; 3].map(|_| Ou::new(0.06, 0.25)),
            road: [0; 3].map(|_| Ou::new(0.25, 0.05)),
            surge: Ou::new(0.7, 6.0),
            turn: Ou::new(0.06, 5.0),
            yaw: 0.0,
            tremor_phase,
            step_phase: 0.0,
            ear_error: 180.0,
        }
    }

    /// The model in effect at `speed_mps` (`auto` resolved).
    pub fn active(&self, speed_mps: f64) -> Model {
        match self.model {
            Model::Auto if speed_mps >= 3.0 => Model::Drive,
            Model::Auto if speed_mps >= 0.4 => Model::Walk,
            Model::Auto => Model::Hand,
            other => other,
        }
    }

    /// Advances the body by `dt` seconds at the fix's speed and bearing.
    pub fn step(&mut self, dt: f64, speed_mps: f64, bearing_deg: Option<f64>) {
        self.t += dt;
        let mode = self.active(speed_mps);
        let previous = self.heading;
        let follow = bearing_deg.is_some() && speed_mps >= 0.4;
        if let (true, Some(bearing)) = (follow, bearing_deg) {
            self.heading = bearing.rem_euclid(360.0);
        }
        let (rates, linear) = match mode {
            Model::Table => (
                error_rates(self.q, pose(self.heading, 0.0, 0.0), 2.0),
                [0.0; 3],
            ),
            Model::Hand | Model::Walk => self.hand(dt, mode == Model::Walk),
            Model::Drive | Model::Auto => self.drive(dt, speed_mps, follow, previous),
        };
        self.omega = rates;
        self.linear = linear;
        let rotation = rates.iter().map(|r| r * r).sum::<f64>().sqrt() * dt;
        if rotation > 0.0 {
            let axis = rates.map(|r| r * dt / rotation);
            self.q = q_norm(q_mul(self.q, q_axis(axis, rotation)));
        }
    }

    fn hand(&mut self, dt: f64, walking: bool) -> (Vector, Vector) {
        let tremor = 2.0 * std::f64::consts::PI * self.cal.tremor_hz * self.t;
        let ear = ear_pose(self.heading, self.cal.ear_tilt);
        self.ear_error = angle_deg(self.q, ear);
        let target = if self.at_ear {
            ear
        } else {
            pose(self.heading, self.cal.hand_pitch, self.cal.hand_roll)
        };
        let gain = if self.at_ear { 2.5 } else { 0.8 };
        let restore = error_rates(self.q, target, gain);
        let mut rates = [0.0; 3];
        let mut linear = [0.0; 3];
        for i in 0..3 {
            let drift = self.drift[i].step(dt, &mut self.rng);
            rates[i] = restore[i] + drift + 0.012 * (tremor + self.tremor_phase[i]).sin();
        }
        for (i, value) in linear.iter_mut().enumerate() {
            *value = self.jitter[i].step(dt, &mut self.rng);
        }
        if walking {
            self.walk(dt, &mut rates, &mut linear);
        }
        (rates, linear)
    }

    /// The phone in a holder; the car turns as the fixes show, or by itself without them.
    fn drive(&mut self, dt: f64, speed_mps: f64, follow: bool, previous: f64) -> (Vector, Vector) {
        let yaw_rate = if follow {
            let change = (self.heading - previous + 180.0).rem_euclid(360.0) - 180.0;
            let wanted = (-change.to_radians() / dt).clamp(-0.6, 0.6);
            self.yaw = 0.9 * self.yaw + 0.1 * wanted;
            self.yaw
        } else {
            let rate = self.turn.step(dt, &mut self.rng);
            self.heading = (self.heading - rate.to_degrees() * dt).rem_euclid(360.0);
            rate
        };
        let restore = error_rates(self.q, pose(self.heading, 75.0, 0.0), 3.0);
        let mut rates = [0.0; 3];
        for (i, rate) in rates.iter_mut().enumerate() {
            *rate = restore[i] + 0.15 * self.road[i].step(dt, &mut self.rng);
        }
        let forward = rotate(pose(self.heading, 0.0, 0.0), [0.0, 1.0, 0.0]);
        let left = [-forward[1], forward[0], 0.0];
        let surge = self.surge.step(dt, &mut self.rng);
        let centripetal = speed_mps.max(8.0) * yaw_rate;
        let linear =
            [0, 1, 2].map(|i| forward[i] * surge + left[i] * centripetal + self.road[i].value);
        (rates, linear)
    }

    fn walk(&mut self, dt: f64, rates: &mut Vector, linear: &mut Vector) {
        let before = self.step_phase;
        self.step_phase = (self.step_phase + self.cal.step_hz * dt).rem_euclid(1.0);
        if self.step_phase < before {
            self.steps += 1;
        }
        let phase = 2.0 * std::f64::consts::PI * self.step_phase;
        let half = phase / 2.0 + std::f64::consts::PI * (self.steps % 2) as f64;
        let forward = rotate(pose(self.heading, 0.0, 0.0), [0.0, 1.0, 0.0]);
        let right = [forward[1], -forward[0], 0.0];
        let (bounce, surge, sway) = (
            2.2 * phase.sin(),
            0.9 * (phase + 0.8).sin(),
            0.45 * half.sin(),
        );
        for i in 0..2 {
            linear[i] += forward[i] * surge + right[i] * sway;
        }
        linear[2] += bounce;
        rates[0] += 0.08 * phase.cos();
        rates[1] += 0.12 * half.cos();
        rates[2] += 0.1 * half.cos();
    }

    /// The phone is at the ear: the proximity sensor reads near, the light sensor is covered.
    pub fn near(&self, speed_mps: f64) -> bool {
        self.at_ear && self.active(speed_mps).in_hand() && self.ear_error < NEAR_WITHIN_DEG
    }
}
