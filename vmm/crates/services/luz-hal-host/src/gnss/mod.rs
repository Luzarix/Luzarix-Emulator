// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! GNSS host service (stage A5): the board's `location` console port (hvc7, the guest's /dev/gnss1) and the
//! `gnss` port (hvc6, raw measurements, an empty answer).
//!
//! The fix comes through the hardware HAL: no mock-location provider, no mock flag (ADR 0003). A fix set
//! without speed / bearing gets them from the move since the previous fix (a route played point by point
//! moves like a walk or a drive, and the motion model follows it); every fix is saved to `location.json`.

mod nmea;
mod protocol;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Instant, SystemTime};

use serde::{Deserialize, Serialize};

use luz_signals::places::{self, Place};

use crate::wire::{self, Log};
pub use nmea::{location_answer, nmea, position_line};
pub use protocol::{END_MARK, Request, take_requests};

pub const EARTH_RADIUS_M: f64 = 6_371_000.0;
/// Older previous fixes do not give a speed, seconds.
pub const DERIVE_WINDOW_S: f64 = 30.0;
/// Faster than this is a jump to a new place, not a move.
pub const TELEPORT_MPS: f64 = 90.0;

/// The current fix (`gnss.location.set` returns it).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude_m: f64,
    pub speed_mps: f64,
    pub bearing_deg: f64,
    pub satellites: u32,
    pub hdop: f64,
}

impl Position {
    /// A fix at a place, still.
    pub fn at(latitude: f64, longitude: f64, altitude_m: f64) -> Position {
        Position {
            latitude,
            longitude,
            altitude_m,
            speed_mps: 0.0,
            bearing_deg: 0.0,
            satellites: 9,
            hdop: 0.9,
        }
    }
}

/// The fields `gnss.location.set` changes; the others stay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct PositionUpdate {
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub altitude_m: Option<f64>,
    pub speed_mps: Option<f64>,
    pub bearing_deg: Option<f64>,
    pub satellites: Option<u32>,
    pub hdop: Option<f64>,
}

/// Distance (m, haversine) and initial bearing (degrees from north) from point 1 to point 2.
pub fn movement(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> (f64, f64) {
    let (p1, p2, dl) = (
        lat1.to_radians(),
        lat2.to_radians(),
        (lon2 - lon1).to_radians(),
    );
    let a = ((p2 - p1) / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    let distance = 2.0 * EARTH_RADIUS_M * a.sqrt().min(1.0).asin();
    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    (distance, y.atan2(x).to_degrees().rem_euclid(360.0))
}

struct State {
    fix: Position,
    set_at: Option<Instant>,
    answered: u64,
}

/// Answers the guest HAL's requests with the current fix; [`GnssService::set`] changes it at any time.
#[derive(Clone)]
pub struct GnssService {
    state: Arc<Mutex<State>>,
    device_dir: Option<PathBuf>,
}

impl GnssService {
    /// The service at `fix` (saving every fix in `device_dir/location.json` when given).
    pub fn new(fix: Position, device_dir: Option<PathBuf>) -> GnssService {
        let state = State {
            fix,
            set_at: None,
            answered: 0,
        };
        GnssService {
            state: Arc::new(Mutex::new(state)),
            device_dir,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The current fix.
    pub fn position(&self) -> Position {
        self.lock().fix
    }

    /// Answers served so far.
    pub fn answered(&self) -> u64 {
        self.lock().answered
    }

    /// `gnss.location.set`: changes the fix, deriving speed and bearing from the move.
    pub fn set(&self, update: PositionUpdate) -> Position {
        self.set_at(update, Instant::now())
    }

    /// [`GnssService::set`] at a given moment (tests).
    pub fn set_at(&self, mut update: PositionUpdate, now: Instant) -> Position {
        let mut state = self.lock();
        let recent = state
            .set_at
            .map(|at| now.saturating_duration_since(at).as_secs_f64())
            .filter(|elapsed| *elapsed <= DERIVE_WINDOW_S);
        if let (None, Some(latitude)) = (update.speed_mps, update.latitude) {
            match recent {
                Some(elapsed) => {
                    let longitude = update.longitude.unwrap_or(state.fix.longitude);
                    let (distance, bearing) =
                        movement(state.fix.latitude, state.fix.longitude, latitude, longitude);
                    let speed = distance / elapsed.max(0.05);
                    let moving = speed <= TELEPORT_MPS;
                    update.speed_mps = Some(if moving { speed } else { 0.0 });
                    if update.bearing_deg.is_none() && distance > 0.5 && moving {
                        update.bearing_deg = Some(bearing);
                    }
                }
                None => update.speed_mps = Some(0.0),
            }
        }
        state.set_at = Some(now);
        let fix = &mut state.fix;
        fix.latitude = update.latitude.unwrap_or(fix.latitude);
        fix.longitude = update.longitude.unwrap_or(fix.longitude);
        fix.altitude_m = update.altitude_m.unwrap_or(fix.altitude_m);
        fix.speed_mps = update.speed_mps.unwrap_or(fix.speed_mps);
        fix.bearing_deg = update.bearing_deg.unwrap_or(fix.bearing_deg);
        fix.satellites = update.satellites.unwrap_or(fix.satellites);
        fix.hdop = update.hdop.unwrap_or(fix.hdop);
        let fix = *fix;
        drop(state);
        if let Some(dir) = &self.device_dir {
            let place = Place {
                latitude: fix.latitude,
                longitude: fix.longitude,
                altitude_m: fix.altitude_m,
            };
            let _ = places::save(dir, &place);
        }
        fix
    }

    /// The answer to one request.
    pub fn answer(&self, request: Request, location_port: bool) -> String {
        let mut state = self.lock();
        state.answered += 1;
        match (request, location_port) {
            (Request::Location, true) => location_answer(&state.fix, SystemTime::now()),
            _ => String::new(),
        }
    }

    /// Starts the threads of both ports (`gnss-location`, `gnss-raw`), each connecting to its pipe.
    pub fn start(
        &self,
        location_pipe: &str,
        measurement_pipe: &str,
        log: Log,
    ) -> std::io::Result<()> {
        for (name, pipe, location) in [
            ("gnss-location", location_pipe, true),
            ("gnss-raw", measurement_pipe, false),
        ] {
            let (service, pipe, log) = (self.clone(), pipe.to_string(), log.clone());
            wire::spawn(name, move || {
                let result = wire::connect(&pipe).and_then(|(reader, writer)| {
                    protocol::serve(reader, writer, |request| service.answer(request, location))
                });
                if let Err(error) = result {
                    log(&format!("gnss: {pipe}: {error}"));
                }
            })?;
        }
        Ok(())
    }
}
