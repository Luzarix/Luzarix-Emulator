// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! How often readings go to Android: as fast as its clients ask, at 2 Hz on a device nobody uses while only Android
//! itself listens (ADR 0054), and at once when there is a reason.

use std::time::Instant;

use super::{ActiveSensor, Inner, RATE_HZ, SensorsService};

/// Ticks per message when no motion sensor is on: 5 Hz.
const MAX_STRIDE: u32 = 20;
/// Ticks per message of a device at rest: 2 Hz. The driver repeats the last reading at the rate Android asked.
const REST_STRIDE: u32 = 50;
/// Ids of the motion sensors.
const MOTION: [u32; 6] = [0, 1, 2, 9, 10, 17];

pub(super) struct Pace {
    /// The stride Android's clients need, and whether they are only Android itself.
    asked: u32,
    system_only: bool,
    /// Nobody uses the device.
    resting: bool,
    /// The next message goes out now.
    pub(super) hurry: bool,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace {
            asked: 1,
            system_only: false,
            resting: false,
            hurry: false,
        }
    }
}

impl Pace {
    /// Model ticks per message.
    pub(super) fn stride(&self) -> u32 {
        if self.resting && self.system_only {
            REST_STRIDE
        } else {
            self.asked
        }
    }
}

impl SensorsService {
    /// The sensors Android's clients switched on, or `None` when unknown; returns the stride (model ticks
    /// per message).
    pub fn set_active(&self, sensors: Option<&[ActiveSensor]>) -> u32 {
        let stride = match sensors {
            None => 1,
            Some(list) => {
                let fastest = list
                    .iter()
                    .filter(|s| {
                        MOTION.contains(&((s.handle & 0xFF_FFFF) as u32)) && s.period_ms > 0.0
                    })
                    .map(|s| s.period_ms)
                    .fold(f64::INFINITY, f64::min);
                if fastest.is_finite() {
                    let ticks = (fastest * f64::from(RATE_HZ) / 1000.0) as i64;
                    ticks.clamp(1, i64::from(MAX_STRIDE)) as u32
                } else {
                    MAX_STRIDE
                }
            }
        };
        self.change(|inner| {
            inner.pace.asked = stride;
            inner.pace.system_only = sensors.is_some_and(|list| list.iter().all(|s| s.system));
        })
    }

    /// Whether nobody uses the device. Readings for Android alone are then sent at 2 Hz; the first use brings the usual
    /// rate back at once.
    pub fn rest(&self, resting: bool) {
        if self.lock().pace.resting != resting {
            self.change(|inner| inner.pace.resting = resting);
        }
    }

    /// Applies `change` and says when it changes the rate; returns the stride.
    fn change(&self, change: impl FnOnce(&mut Inner)) -> u32 {
        let mut inner = self.lock();
        let was = inner.pace.stride();
        change(&mut inner);
        let stride = inner.pace.stride();
        if stride < was {
            self.hurry(&mut inner);
        }
        drop(inner);
        if stride != was {
            let hz = f64::from(RATE_HZ) / f64::from(stride);
            (self.log)(&format!("sensors: {hz:.0} Hz"));
        }
        stride
    }

    /// The next message goes out now.
    pub(super) fn hurry(&self, inner: &mut Inner) {
        inner.pace.hurry = true;
        self.shared.hurried.notify_all();
    }

    /// Waits until `deadline` or until there is a reason to send at once; whether there was one.
    pub(super) fn hurried_before(&self, deadline: Instant) -> bool {
        let left = deadline.saturating_duration_since(Instant::now());
        let (mut inner, _) = self
            .shared
            .hurried
            .wait_timeout_while(self.lock(), left, |inner| !inner.pace.hurry)
            .unwrap_or_else(|p| p.into_inner());
        std::mem::take(&mut inner.pace.hurry)
    }
}
