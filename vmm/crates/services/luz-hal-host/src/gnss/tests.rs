// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The GNSS cases of `tests/runtime/test_places_gnss.py`, and the console protocol.

use std::io::Cursor;
use std::time::{Duration, Instant};

use super::*;
use crate::clock::{epoch_millis, utc};

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "luz-hal-host-{name}-{}-{}",
        std::process::id(),
        luz_signals::random::os_u64()
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn move_distance_and_bearing() {
    let (distance, bearing) = movement(55.75, 37.61, 55.76, 37.61);
    assert!(1100.0 < distance && distance < 1120.0 && !(0.5..=359.5).contains(&bearing));
    let (distance, bearing) = movement(55.75, 37.61, 55.75, 37.62);
    assert!(620.0 < distance && distance < 640.0 && 89.0 < bearing && bearing < 91.0);
}

#[test]
fn position_gets_speed_and_bearing_from_the_move() {
    let dir = scratch("gnss");
    let service = GnssService::new(Position::at(55.75, 37.61, 0.0), Some(dir.clone()));
    let start = Instant::now();
    let at = |latitude, longitude| PositionUpdate {
        latitude: Some(latitude),
        longitude: Some(longitude),
        ..PositionUpdate::default()
    };
    service.set_at(at(55.75, 37.61), start);
    let fix = service.set_at(at(55.75, 37.61001), start + Duration::from_millis(500));
    assert!(
        0.8 < fix.speed_mps && fix.speed_mps < 1.6,
        "{}",
        fix.speed_mps
    );
    assert!(85.0 < fix.bearing_deg && fix.bearing_deg < 95.0);
    let jump = service.set_at(at(40.0, -74.0), start + Duration::from_millis(1000));
    assert_eq!(jump.speed_mps, 0.0);
    let stored: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("location.json")).unwrap()).unwrap();
    assert_eq!(stored["latitude"], 40.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_location_answer_starts_with_the_line_the_aidl_hal_parses() {
    let now = utc(2026, 12, 3, 15, 21, 48);
    let mut fix = Position::at(55.7558, 37.6173, 150.0);
    (fix.speed_mps, fix.bearing_deg) = (1.5, 90.0);
    let answer = location_answer(&fix, now);
    let lines: Vec<&str> = answer.split('\n').collect();
    let values: Vec<&str> = lines[0].split(',').collect();
    assert!(values.len() == 12 && values[..2] == ["Fix", "GPS"]);
    let numbers: Vec<f64> = values[2..].iter().map(|v| v.parse().unwrap()).collect();
    assert_eq!(numbers[..4], [55.7558, 37.6173, 150.0, 1.5]);
    assert_eq!(numbers[5], 90.0);
    assert_eq!(values[8].parse::<i64>().unwrap(), epoch_millis(now));
    assert!(lines[1].starts_with("$GPGGA,") && lines[2].starts_with("$GPRMC,"));
}

#[test]
fn nmea_matches_the_python_runtime() {
    let now = utc(2026, 12, 3, 15, 21, 48);
    let mut fix = Position::at(55.7558, -37.6173, 150.0);
    (fix.speed_mps, fix.bearing_deg) = (1.5, -90.0);
    let expected = "$GPGGA,152148.00,5545.3480,N,03737.0380,W,1,09,0.9,150.0,M,0.0,M,,*44\n\
                    $GPRMC,152148.00,A,5545.3480,N,03737.0380,W,2.9,270.0,031226,,,A*48\n";
    assert_eq!(nmea(&fix, now), expected);
    assert_eq!(
        position_line(&fix, now),
        "Fix,GPS,55.7558000,-37.6173000,150.0,1.50,4.5,270.0,1796311308000,0.5,5.0,0\n"
    );
}

#[test]
fn requests_are_cut_out_of_the_stream() {
    let mut pending = b"xxCMD_GET_LOCATIONCMD_GET_RAWMEASUREMENTCMD_GET_LOC".to_vec();
    assert_eq!(
        take_requests(&mut pending),
        [Request::Location, Request::Measurement]
    );
    assert_eq!(pending, b"CMD_GET_LOC");
    let mut junk = b"CMD_GET_SOMETHING_ELSE_ENTIRELY".to_vec();
    assert!(take_requests(&mut junk).is_empty());
    assert!(!junk.starts_with(b"CMD_GET_"));
}

#[test]
fn each_port_answers_with_the_end_mark() {
    let service = GnssService::new(Position::at(1.0, 2.0, 3.0), None);
    let mut out = Vec::new();
    let input = Cursor::new(b"CMD_GET_LOCATION".to_vec());
    protocol::serve(input, &mut out, |r| service.answer(r, true)).unwrap();
    assert!(out.starts_with(b"Fix,GPS,1.0000000,2.0000000,3.0,") && out.ends_with(END_MARK));
    let mut raw = Vec::new();
    let input = Cursor::new(b"CMD_GET_RAWMEASUREMENT".to_vec());
    protocol::serve(input, &mut raw, |r| service.answer(r, false)).unwrap();
    assert_eq!(raw, END_MARK);
    assert_eq!(service.answered(), 2);
}
