// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Names of refreshed layers (ADR 0016): the first layer's name and the day, `YYYY-MM-DD` (UTC).

use std::time::{SystemTime, UNIX_EPOCH};

/// `Google services 2026-12-03` → `Google services`: a refreshed layer is named after the first one and the day.
pub(super) fn base_name(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((base, date)) if is_date(date) => base,
        _ => name,
    }
}

fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.char_indices().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        })
}

/// `YYYY-MM-DD` of today (UTC).
pub(super) fn today() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    let (year, month, day) = civil(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Days since 1970-01-01 → (year, month, day) of the proleptic Gregorian calendar.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_carry_the_day_once() {
        assert_eq!(base_name("Google services 2026-12-03"), "Google services");
        assert_eq!(base_name("Google services"), "Google services");
        assert_eq!(base_name("Pixel 2026"), "Pixel 2026");
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_790), (2026, 12, 3));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }
}
