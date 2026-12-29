// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Sensors host service over hvc18 (control) / hvc19 (data), the Cuttlefish `sensors_simulator` protocol:
//! 8-byte header (u32 command | response bit 31, u32 size) + one text report per message.
//!
//! Values come from the device's motion model (`luz_signals::motion`): accelerometer, gyroscope,
//! magnetometer and their uncalibrated twins at up to 100 Hz, pressure, temperature and humidity at 5 Hz,
//! light at 2 Hz, proximity every 2 s and when it changes. The model follows the GNSS fix and, through
//! `in_call`, the modem. `sensor.set` pins one sensor (tests), `sensor.model.set` picks the motion model
//! and drops the pins; the choice and the sensor character are kept in `sensors.json`. The loop runs only
//! as fast as Android's clients ask (`set_active`, from the agent's `sensors.active`), and on a device nobody uses at
//! 2 Hz while only Android itself listens (`rest`, ADR 0054): `pace`. When it runs at all, and why a message must never be cut
//! in two: `gate`.

mod gate;
mod pace;
mod readings;
mod serve;
#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use luz_signals::Error;
use luz_signals::motion::{Calibration, Model, MotionModel, MotionStatus};
use luz_signals::random::Rng;

use crate::clock::civil;
use crate::gnss::GnssService;
use crate::wire::Log;

use gate::Gate;
use pace::Pace;

/// Model ticks per second.
pub const RATE_HZ: u32 = 100;
/// Cuttlefish / goldfish sensor ids and report names, in report order.
pub const SENSORS: [(&str, u32, &str); 11] = [
    ("accelerometer", 0, "acceleration"),
    ("gyroscope", 1, "gyroscope"),
    ("magnetometer", 2, "magnetic"),
    ("ambient_temperature", 4, "temperature"),
    ("proximity", 5, "proximity"),
    ("light", 6, "light"),
    ("pressure", 7, "pressure"),
    ("humidity", 8, "humidity"),
    ("magnetometer_uncalibrated", 9, "magnetic-uncalibrated"),
    ("gyroscope_uncalibrated", 10, "gyroscope-uncalibrated"),
    (
        "accelerometer_uncalibrated",
        17,
        "acceleration-uncalibrated",
    ),
];

/// The host's local time (hour, minute) for the light sensor.
pub type LocalTimeFn = Arc<dyn Fn() -> (u32, u32) + Send + Sync>;
/// Whether a call holds the phone at the ear (from the modem).
pub type InCallFn = Arc<dyn Fn() -> bool + Send + Sync>;

/// Local time at a fixed UTC offset (seconds).
pub fn local_time_at(offset_seconds: i64) -> LocalTimeFn {
    Arc::new(move || {
        let now = civil(std::time::SystemTime::now(), offset_seconds);
        (now.hour, now.minute)
    })
}

/// A sensor Android's clients switched on (agent `sensors.active`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ActiveSensor {
    pub handle: i64,
    pub period_ms: f64,
    /// Only Android itself listens, to turn the picture; an older agent does not say it.
    #[serde(default)]
    pub system: bool,
}

/// What `sensor.model.status` / `sensor.model.set` return.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensorsStatus {
    #[serde(flatten)]
    pub motion: MotionStatus,
    pub pinned: Vec<String>,
    pub rate_hz: f64,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    model: Model,
    calibration: Option<Calibration>,
}

struct Inner {
    model: MotionModel,
    pins: Vec<(String, Vec<f64>)>,
    climate: [f64; 2],
    near: bool,
    pace: Pace,
    rate_hz: f64,
    gate: Gate,
}

struct Shared {
    inner: Mutex<Inner>,
    /// The gate changed.
    turned: Condvar,
    /// There is a reason to send before the next message is due.
    hurried: Condvar,
}

/// The sensors of one device.
#[derive(Clone)]
pub struct SensorsService {
    shared: Arc<Shared>,
    path: Option<PathBuf>,
    gnss: Option<GnssService>,
    in_call: Option<InCallFn>,
    local_time: LocalTimeFn,
    log: Log,
}

/// The id of a sensor name.
pub fn sensor_id(name: &str) -> Option<u32> {
    SENSORS
        .iter()
        .find(|(n, ..)| *n == name)
        .map(|(_, id, _)| *id)
}

/// The bit mask of every sensor the board has (the answer to `list-sensors`).
pub fn sensor_mask() -> u64 {
    SENSORS.iter().map(|(_, id, _)| 1u64 << id).sum()
}

impl SensorsService {
    /// The service of the device in `device_dir` (none: nothing kept), following `gnss` and `in_call`.
    pub fn open(
        device_dir: Option<&Path>,
        gnss: Option<GnssService>,
        in_call: Option<InCallFn>,
        local_time: LocalTimeFn,
        log: Log,
    ) -> Result<SensorsService, Error> {
        let path = device_dir.map(|d| d.join("sensors.json"));
        let stored = path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Stored>(&t).ok());
        let (model, calibration) = match stored {
            Some(s) => (s.model, s.calibration),
            None => (Model::Auto, None),
        };
        let mut rng = Rng::from_os();
        let inner = Inner {
            model: MotionModel::new(calibration.unwrap_or_else(Calibration::random), model),
            pins: Vec::new(),
            climate: [rng.uniform(21.5, 25.5), rng.uniform(32.0, 50.0)],
            near: false,
            pace: Pace::default(),
            rate_hz: 0.0,
            gate: Gate::default(),
        };
        let service = SensorsService {
            shared: Arc::new(Shared {
                inner: Mutex::new(inner),
                turned: Condvar::new(),
                hurried: Condvar::new(),
            }),
            path,
            gnss,
            in_call,
            local_time,
            log,
        };
        service.save(&service.lock())?;
        Ok(service)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.shared.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn save(&self, inner: &Inner) -> Result<(), Error> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let stored = Stored {
            model: inner.model.model,
            calibration: Some(inner.model.cal.clone()),
        };
        let text =
            serde_json::to_string_pretty(&stored).map_err(|e| Error::invalid(e.to_string()))?;
        fs::write(path, text + "\n")?;
        Ok(())
    }

    /// `sensor.set`: pins `sensor` to `values` until the next `set_model`.
    pub fn set(&self, sensor: &str, values: &[f64]) -> Result<(), Error> {
        if sensor_id(sensor).is_none() {
            return Err(Error::invalid(format!("unknown sensor {sensor}")));
        }
        let mut inner = self.lock();
        match inner.pins.iter_mut().find(|(name, _)| name == sensor) {
            Some((_, pinned)) => *pinned = values.to_vec(),
            None => inner.pins.push((sensor.to_string(), values.to_vec())),
        }
        self.hurry(&mut inner);
        Ok(())
    }

    /// `sensor.model.set`: the motion model (and heading); drops the pins.
    pub fn set_model(&self, model: &str, heading_deg: Option<f64>) -> Result<SensorsStatus, Error> {
        let model: Model = model.parse().map_err(Error::invalid)?;
        {
            let mut inner = self.lock();
            inner.model.model = model;
            if let Some(heading) = heading_deg {
                inner.model.heading = heading.rem_euclid(360.0);
            }
            inner.pins.clear();
            self.save(&inner)?;
            self.hurry(&mut inner);
        }
        (self.log)(&format!("sensors: motion model {model}"));
        Ok(self.describe())
    }

    /// `sensor.model.status`.
    pub fn describe(&self) -> SensorsStatus {
        let speed = self.gnss.as_ref().map_or(0.0, |g| g.position().speed_mps);
        let inner = self.lock();
        let mut pinned: Vec<String> = inner.pins.iter().map(|(n, _)| n.clone()).collect();
        pinned.sort();
        SensorsStatus {
            motion: inner.model.describe(speed),
            pinned,
            rate_hz: (inner.rate_hz * 10.0).round() / 10.0,
        }
    }
}
