// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use super::Scratch;
use crate::places::{SPREAD_DEG, host_country, initial, load};

#[test]
fn place_is_a_city_of_the_country_and_kept() {
    let dir = Scratch::create("place");
    let first = initial(&dir.0, None, Some("RU"), 3).unwrap();
    assert!((first.latitude - 55.7558).abs() <= SPREAD_DEG + 1e-9);
    assert!((first.longitude - 37.6173).abs() <= SPREAD_DEG + 1e-9);
    assert_eq!(initial(&dir.0, None, Some("JP"), 3).unwrap(), first);
    let other = Scratch::create("place-other");
    assert_ne!(initial(&other.0, None, None, 3).unwrap().latitude, 37.4220);
}

#[test]
fn a_known_place_goes_before_the_country() {
    let dir = Scratch::create("place-near");
    let fix = initial(&dir.0, Some((60.17, 24.94)), Some("DE"), 1).unwrap();
    assert!((fix.latitude - 60.17).abs() <= SPREAD_DEG + 1e-9);
    assert!((fix.longitude - 24.94).abs() <= SPREAD_DEG + 1e-9);
}

#[test]
fn without_a_country_the_host_offset_decides() {
    assert_eq!(host_country(3), "RU");
    assert_eq!(host_country(-5), "US");
    assert_eq!(host_country(13), "GB");
    let dir = Scratch::create("place-host");
    let fix = initial(&dir.0, None, Some("XX"), 9).unwrap();
    assert!((fix.latitude - 35.6762).abs() <= SPREAD_DEG + 1e-9);
}

#[test]
fn a_stored_position_with_text_numbers_is_read() {
    let dir = Scratch::create("place-text");
    std::fs::write(
        dir.0.join("location.json"),
        r#"{"latitude": "40.5", "longitude": -74, "altitude_m": 3}"#,
    )
    .unwrap();
    let fix = load(&dir.0).unwrap();
    assert_eq!(
        (fix.latitude, fix.longitude, fix.altitude_m),
        (40.5, -74.0, 3.0)
    );
}
