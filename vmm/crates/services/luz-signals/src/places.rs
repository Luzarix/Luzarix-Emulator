// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where a device is when nobody has said (stage A5): a city of its country, kept in `location.json`.
//!
//! The country is the mobile operator's. Without a mobile network the device is where its proxy leaves to the internet
//! (ADR 0053), else in the country the UTC offset suggests. The device gets a random spot within a few km of the city centre, so devices of one host
//! are not stacked on one point, and keeps its spot across starts (the GNSS service saves every fix).

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::random::Rng;

/// City (latitude, longitude, altitude m) per country of the curated operator list.
pub const CITIES: [(&str, f64, f64, f64); 23] = [
    ("RU", 55.7558, 37.6173, 156.0),
    ("UA", 50.4501, 30.5234, 179.0),
    ("BY", 53.9006, 27.5590, 220.0),
    ("KZ", 43.2389, 76.8897, 800.0),
    ("UZ", 41.2995, 69.2401, 455.0),
    ("US", 40.7128, -74.0060, 10.0),
    ("DE", 52.5200, 13.4050, 34.0),
    ("GB", 51.5074, -0.1278, 11.0),
    ("FR", 48.8566, 2.3522, 35.0),
    ("IT", 41.9028, 12.4964, 21.0),
    ("ES", 40.4168, -3.7038, 667.0),
    ("PL", 52.2297, 21.0122, 100.0),
    ("TR", 41.0082, 28.9784, 39.0),
    ("CN", 39.9042, 116.4074, 44.0),
    ("BR", -23.5505, -46.6333, 760.0),
    ("CA", 43.6532, -79.3832, 76.0),
    ("AM", 40.1792, 44.4991, 990.0),
    ("GE", 41.7151, 44.8271, 490.0),
    ("AZ", 40.4093, 49.8671, 0.0),
    ("KG", 42.8746, 74.5698, 800.0),
    ("MD", 47.0105, 28.8638, 85.0),
    ("JP", 35.6762, 139.6503, 40.0),
    ("KR", 37.5665, 126.9780, 38.0),
];
/// Host UTC offset (hours) → a country of that offset, for devices without a mobile network.
const OFFSET_COUNTRIES: [(i32, &str); 12] = [
    (3, "RU"),
    (2, "UA"),
    (1, "DE"),
    (0, "GB"),
    (-3, "BR"),
    (-4, "US"),
    (-5, "US"),
    (5, "UZ"),
    (6, "KG"),
    (4, "AZ"),
    (8, "CN"),
    (9, "JP"),
];
/// The height above the sea of a city nobody knows it of; most of them are not far from it.
const UNKNOWN_ALTITUDE_M: f64 = 60.0;
/// How far from the city centre a device may be, degrees.
pub const SPREAD_DEG: f64 = 0.03;

/// A stored position (`location.json`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude_m: f64,
}

/// The country the host's UTC offset (whole hours, floor of the offset as the Python runtime takes it)
/// suggests; `GB` for others.
pub fn host_country(utc_offset_hours: i32) -> &'static str {
    OFFSET_COUNTRIES
        .iter()
        .find(|(offset, _)| *offset == utc_offset_hours)
        .map_or("GB", |(_, country)| country)
}

fn city(country: &str) -> Option<(f64, f64, f64)> {
    CITIES
        .iter()
        .find(|(code, ..)| *code == country)
        .map(|&(_, lat, lon, alt)| (lat, lon, alt))
}

/// The device's stored fix, or a random spot (saved): around `near`, else in a city of `country`, else in one of the
/// country that `utc_offset_hours` suggests.
pub fn initial(
    device_dir: &Path,
    near: Option<(f64, f64)>,
    country: Option<&str>,
    utc_offset_hours: i32,
) -> Result<Place, Error> {
    if let Some(stored) = load(device_dir) {
        return Ok(stored);
    }
    let code = country.unwrap_or("").to_uppercase();
    let (lat, lon, alt) = near
        .map(|(lat, lon)| (lat, lon, UNKNOWN_ALTITUDE_M))
        .or_else(|| city(&code))
        .or_else(|| city(host_country(utc_offset_hours)))
        .unwrap_or((51.5074, -0.1278, 11.0));
    let mut rng = Rng::from_os();
    let round6 = |v: f64| (v * 1e6).round() / 1e6;
    let fix = Place {
        latitude: round6(lat + rng.uniform(-SPREAD_DEG, SPREAD_DEG)),
        longitude: round6(lon + rng.uniform(-SPREAD_DEG, SPREAD_DEG)),
        altitude_m: alt + rng.uniform(-5.0, 15.0),
    };
    save(device_dir, &fix)?;
    Ok(fix)
}

/// The stored fix of `location.json` (numbers or numeric strings), `None` when there is none.
pub fn load(device_dir: &Path) -> Option<Place> {
    let text = fs::read_to_string(device_dir.join("location.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let number = |key: &str| match value.get(key)? {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    };
    Some(Place {
        latitude: number("latitude")?,
        longitude: number("longitude")?,
        altitude_m: number("altitude_m")?,
    })
}

/// Writes `location.json`.
pub fn save(device_dir: &Path, fix: &Place) -> Result<(), Error> {
    let text = serde_json::to_string_pretty(fix).map_err(|e| Error::invalid(e.to_string()))?;
    fs::write(device_dir.join("location.json"), text + "\n")?;
    Ok(())
}
