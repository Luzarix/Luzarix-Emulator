// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The answer to the HAL's `CMD_GET_LOCATION`: the `Fix` line the AIDL HAL parses, then `$GPGGA` + `$GPRMC`.

use std::time::SystemTime;

use super::Position;
use crate::clock::{civil, epoch_millis};

pub const KNOTS_PER_MPS: f64 = 1.943844;

fn checksum(body: &str) -> String {
    let value = body.bytes().fold(0u8, |acc, b| acc ^ b);
    format!("{value:02X}")
}

fn sentence(body: &str) -> String {
    format!("${body}*{}", checksum(body))
}

fn coordinate(
    value: f64,
    degree_digits: usize,
    positive: &str,
    negative: &str,
) -> (String, String) {
    let hemisphere = if value >= 0.0 { positive } else { negative };
    let value = value.abs();
    let degrees = value.trunc();
    let minutes = (value - degrees) * 60.0;
    let text = format!(
        "{:0width$}{minutes:07.4}",
        degrees as i64,
        width = degree_digits
    );
    (text, hemisphere.to_string())
}

/// The fix as the AIDL HAL's `FixLocationParser` reads it; accuracy from the HDOP (about 5 m per unit).
pub fn position_line(fix: &Position, now: SystemTime) -> String {
    let accuracy = (fix.hdop * 5.0).max(3.0);
    format!(
        "Fix,GPS,{:.7},{:.7},{:.1},{:.2},{accuracy:.1},{:.1},{},0.5,5.0,0\n",
        fix.latitude,
        fix.longitude,
        fix.altitude_m,
        fix.speed_mps,
        fix.bearing_deg.rem_euclid(360.0),
        epoch_millis(now)
    )
}

/// `$GPGGA` + `$GPRMC` for `fix` at `now` (UTC).
pub fn nmea(fix: &Position, now: SystemTime) -> String {
    let c = civil(now, 0);
    let clock = format!(
        "{:02}{:02}{:02}.{:02}",
        c.hour,
        c.minute,
        c.second,
        c.micros / 10_000
    );
    let date = format!("{:02}{:02}{:02}", c.day, c.month, c.year.rem_euclid(100));
    let (lat, ns) = coordinate(fix.latitude, 2, "N", "S");
    let (lon, ew) = coordinate(fix.longitude, 3, "E", "W");
    let gga = sentence(&format!(
        "GPGGA,{clock},{lat},{ns},{lon},{ew},1,{:02},{:.1},{:.1},M,0.0,M,,",
        fix.satellites, fix.hdop, fix.altitude_m
    ));
    let rmc = sentence(&format!(
        "GPRMC,{clock},A,{lat},{ns},{lon},{ew},{:.1},{:.1},{date},,,A",
        fix.speed_mps * KNOTS_PER_MPS,
        fix.bearing_deg.rem_euclid(360.0)
    ));
    format!("{gga}\n{rmc}\n")
}

/// The answer to `CMD_GET_LOCATION`: the `Fix` line, then NMEA.
pub fn location_answer(fix: &Position, now: SystemTime) -> String {
    position_line(fix, now) + &nmea(fix, now)
}
