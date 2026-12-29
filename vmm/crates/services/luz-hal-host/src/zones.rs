// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Time zones of the modem's NITZ and SMS time stamps without a zone database: a table generated from
//! tzdata (`data/zones.txt`) with every change 2026-2036; after that the last state holds.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::SystemTime;

use crate::clock::epoch_millis;

struct Table {
    countries: HashMap<&'static str, &'static str>,
    /// Zone → `(since epoch seconds, offset seconds, summer time)`, ascending.
    zones: HashMap<&'static str, Vec<(i64, i64, bool)>>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| parse(include_str!("../data/zones.txt")))
}

fn change(since: i64, offset: &str, dst: &str) -> (i64, i64, bool) {
    (since, offset.parse().unwrap_or(0), dst == "1")
}

fn parse(text: &'static str) -> Table {
    let mut countries = HashMap::new();
    let mut zones = HashMap::new();
    for line in text.lines() {
        let mut fields = line.split('\t');
        match (fields.next(), fields.next()) {
            (Some("C"), Some(country)) => {
                if let Some(zone) = fields.next() {
                    countries.insert(country, zone);
                }
            }
            (Some("Z"), Some(zone)) => {
                let (Some(offset), Some(dst)) = (fields.next(), fields.next()) else {
                    continue;
                };
                let mut changes = vec![change(i64::MIN, offset, dst)];
                changes.extend(fields.filter_map(|entry| {
                    let mut parts = entry.split(',');
                    let since = parts.next()?.parse().ok()?;
                    Some(change(since, parts.next()?, parts.next()?))
                }));
                zones.insert(zone, changes);
            }
            _ => {}
        }
    }
    Table { countries, zones }
}

/// IANA zone of a country (ISO 3166 alpha-2): the capital's for the big ones; `Etc/UTC` when unknown.
pub fn country_zone(country: &str) -> &'static str {
    let code: String = country.to_uppercase().chars().take(2).collect();
    table()
        .countries
        .get(code.as_str())
        .copied()
        .unwrap_or("Etc/UTC")
}

/// Offset from UTC (seconds) and whether summer time holds in `zone` at `at`; an unknown zone is UTC.
pub fn zone_offset(zone: &str, at: SystemTime) -> (i64, bool) {
    let seconds = epoch_millis(at).div_euclid(1000);
    let Some(changes) = table().zones.get(zone) else {
        return (0, false);
    };
    let after = changes.partition_point(|change| change.0 <= seconds);
    changes
        .get(after.saturating_sub(1))
        .map_or((0, false), |change| (change.1, change.2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::utc;

    #[test]
    fn countries_and_offsets() {
        assert_eq!(country_zone("RU"), "Europe/Moscow");
        assert_eq!(country_zone("us"), "America/New_York");
        assert_eq!(country_zone(""), "Etc/UTC");
        let summer = utc(2026, 7, 1, 12, 0, 0);
        assert_eq!(zone_offset("America/New_York", summer), (-14_400, true));
        let winter = utc(2027, 1, 15, 12, 0, 0);
        assert_eq!(zone_offset("America/New_York", winter), (-18_000, false));
        assert_eq!(zone_offset("Europe/Moscow", summer), (10_800, false));
        assert_eq!(zone_offset("No/Such", summer), (0, false));
    }
}
