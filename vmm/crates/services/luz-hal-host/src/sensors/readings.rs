// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The values of one data message and their wire form.

use super::{Inner, RATE_HZ, SENSORS, SensorsService};

/// Ticks between the slow readings: 5 Hz climate, 2 Hz light, proximity every 2 s, the call state at 10 Hz.
pub const SLOW_EVERY: i64 = 20;
pub const LIGHT_EVERY: i64 = 50;
pub const PROXIMITY_EVERY: i64 = 200;
pub const CALL_EVERY: i64 = 10;
/// The goldfish proximity sensor's range: far; near is below it.
pub const FAR_CM: f64 = 1.0;
pub const NEAR_CM: f64 = 0.0;
/// The light sensor against the head, lux.
pub const COVERED_LUX: (f64, f64) = (0.0, 3.0);
/// `UPDATE_HAL` of the simulator protocol.
pub const UPDATE_HAL: u32 = 2;

/// Sensor name → values, in the order they are sent.
pub type Values = Vec<(&'static str, Vec<f64>)>;

fn round_to(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (value * scale).round() / scale
}

fn put(values: &mut Values, name: &'static str, data: Vec<f64>) {
    match values.iter_mut().find(|(n, _)| *n == name) {
        Some((_, slot)) => *slot = data,
        None => values.push((name, data)),
    }
}

impl SensorsService {
    /// The values to send at model tick `tick`, `stride` ticks after the last message (the model advanced by
    /// as many periods).
    pub fn readings(&self, tick: i64, stride: i64) -> Values {
        let due = |every: i64| tick.div_euclid(every) != (tick - stride).div_euclid(every);
        let fix = self.gnss.as_ref().map(|g| g.position());
        let speed = fix.map_or(0.0, |f| f.speed_mps);
        let bearing = fix.map(|f| f.bearing_deg);
        let latitude = fix.map_or(45.0, |f| f.latitude);
        let altitude = fix.map_or(0.0, |f| f.altitude_m);
        let in_call = match &self.in_call {
            Some(check) if due(CALL_EVERY) => Some(check()),
            _ => None,
        };
        let mut guard = self.lock();
        let inner = &mut *guard;
        let model = &mut inner.model;
        if let Some(at_ear) = in_call {
            model.at_ear = at_ear;
        }
        model.step(stride as f64 / f64::from(RATE_HZ), speed, bearing);
        let near = model.near(speed);
        let changed = near != inner.near;
        inner.near = near;
        let (accel, gyro, mag) = (
            model.accelerometer(),
            model.gyroscope(),
            model.magnetometer(latitude),
        );
        let mut values: Values = vec![
            ("accelerometer", accel.to_vec()),
            ("gyroscope", gyro.to_vec()),
            ("magnetometer", mag.to_vec()),
            ("accelerometer_uncalibrated", accel.to_vec()),
            ("gyroscope_uncalibrated", gyro.to_vec()),
            ("magnetometer_uncalibrated", mag.to_vec()),
        ];
        self.slow_readings(inner, &mut values, &due, (near, changed), altitude);
        drop(guard);
        if changed {
            let place = if near {
                "at the ear"
            } else {
                "away from the ear"
            };
            (self.log)(&format!("sensors: phone {place}"));
        }
        values
    }

    /// Climate, light, proximity when due (or when the phone came to or left the ear), then the pins.
    fn slow_readings(
        &self,
        inner: &mut Inner,
        values: &mut Values,
        due: &dyn Fn(i64) -> bool,
        (near, changed): (bool, bool),
        altitude: f64,
    ) {
        if due(SLOW_EVERY) {
            inner.climate[0] += inner.model.rng.gauss(0.0, 0.002);
            inner.climate[1] += inner.model.rng.gauss(0.0, 0.01);
            values.push(("pressure", vec![inner.model.pressure(altitude)]));
            values.push(("ambient_temperature", vec![round_to(inner.climate[0], 2)]));
            values.push(("humidity", vec![round_to(inner.climate[1], 1)]));
        }
        if due(LIGHT_EVERY) || changed {
            let lux = if near {
                inner.model.rng.uniform(COVERED_LUX.0, COVERED_LUX.1)
            } else {
                let (hour, minute) = (self.local_time)();
                inner.model.light(hour, minute)
            };
            values.push(("light", vec![round_to(lux, 1)]));
        }
        if due(PROXIMITY_EVERY) || changed {
            values.push(("proximity", vec![if near { NEAR_CM } else { FAR_CM }]));
        }
        for (name, pinned) in &inner.pins {
            if let Some((known, ..)) = SENSORS.iter().find(|(n, ..)| n == name) {
                put(values, known, pinned.clone());
            }
        }
    }
}

/// One message of the simulator protocol: the header (command | response bit, size) and the payload.
pub fn message(payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 + payload.len());
    bytes.extend_from_slice(&(UPDATE_HAL | (1 << 31)).to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

/// The messages of `values`: one `<report name>:<v>:<v>…\n` each, values with 5 decimals.
pub fn batch(values: &Values) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (name, data) in values {
        let Some((_, _, report)) = SENSORS.iter().find(|(n, ..)| n == name) else {
            continue;
        };
        let numbers: Vec<String> = data.iter().map(|v| format!("{v:.5}")).collect();
        let line = format!("{report}:{}\n", numbers.join(":"));
        bytes.extend_from_slice(&message(line.as_bytes()));
    }
    bytes
}
