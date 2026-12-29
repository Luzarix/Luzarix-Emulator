// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Civil time without a time-zone database: a moment as UTC (or at a given offset) calendar fields.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A moment as calendar fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Civil {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub micros: u32,
}

/// Milliseconds since the epoch.
pub fn epoch_millis(at: SystemTime) -> i64 {
    match at.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_millis() as i64,
        Err(before) => -(before.duration().as_millis() as i64),
    }
}

/// The calendar fields of `at` shifted by `offset_seconds` (0: UTC).
pub fn civil(at: SystemTime, offset_seconds: i64) -> Civil {
    let micros_total = match at.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_micros() as i64,
        Err(before) => -(before.duration().as_micros() as i64),
    } + offset_seconds * 1_000_000;
    let seconds = micros_total.div_euclid(1_000_000);
    let micros = micros_total.rem_euclid(1_000_000) as u32;
    let days = seconds.div_euclid(86_400);
    let of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = from_days(days);
    Civil {
        year,
        month,
        day,
        hour: (of_day / 3600) as u32,
        minute: (of_day % 3600 / 60) as u32,
        second: (of_day % 60) as u32,
        micros,
    }
}

/// Year, month, day of a day count since 1970-01-01 (H. Hinnant's algorithm).
fn from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The moment of a UTC calendar date and time (tests and fixtures).
pub fn utc(year: i64, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> SystemTime {
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * i64::from(m) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds =
        days * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
    UNIX_EPOCH + Duration::from_secs(seconds.max(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        let at = utc(2026, 12, 3, 15, 21, 48);
        assert_eq!(epoch_millis(at), 1_796_311_308_000);
        let c = civil(at, 0);
        assert_eq!(
            (c.year, c.month, c.day, c.hour, c.minute, c.second),
            (2026, 12, 3, 15, 21, 48)
        );
        let moscow = civil(at, 3 * 3600);
        assert_eq!((moscow.hour, moscow.day), (18, 3));
        let leap = civil(utc(2024, 2, 29, 23, 59, 59), 1);
        assert_eq!((leap.month, leap.day, leap.hour), (3, 1, 0));
    }
}
