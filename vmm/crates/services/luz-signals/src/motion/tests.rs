// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The cases of `tests/runtime/test_motion.py`.

use super::geometry::norm;
use super::*;

const DT: f64 = 1.0 / 50.0;

fn model(name: Model) -> MotionModel {
    let mut cal = Calibration::random();
    cal.hand_pitch = 45.0;
    cal.hand_roll = 0.0;
    cal.heading = 0.0;
    MotionModel::new(cal, name)
}

fn mean(rows: &[Vector]) -> Vector {
    [0, 1, 2].map(|i| rows.iter().map(|r| r[i]).sum::<f64>() / rows.len() as f64)
}

fn angle(a: Vector, b: Vector) -> f64 {
    let dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    (dot / (norm(a) * norm(b))).acos().to_degrees()
}

#[test]
fn pose_conventions() {
    let flat = to_device(pose(0.0, 0.0, 0.0), [0.0, 0.0, G]);
    assert!(flat[0].abs() < 1e-3 && flat[1].abs() < 1e-3 && (flat[2] - G).abs() < 1e-3);
    let upright = to_device(pose(0.0, 90.0, 0.0), [0.0, 0.0, G]);
    assert!((upright[1] - G).abs() < 1e-6 && upright[2].abs() < 1e-6);
    let east = to_device(pose(90.0, 0.0, 0.0), [1.0, 0.0, 0.0]);
    assert!((east[1] - 1.0).abs() < 1e-6);
}

#[test]
fn table_reads_gravity_and_still_gyro() {
    let mut m = model(Model::Table);
    let (mut accel, mut gyro) = (Vec::new(), Vec::new());
    for _ in 0..400 {
        m.step(DT, 0.0, None);
        accel.push(m.accelerometer());
        gyro.push(m.gyroscope());
    }
    let settled = mean(&accel[200..]);
    assert!((settled[2] - G).abs() < 0.1 && settled[0].abs() < 0.1 && settled[1].abs() < 0.1);
    assert!(mean(&gyro[200..]).iter().all(|c| c.abs() < 0.01));
    let distinct: std::collections::HashSet<[i64; 3]> = accel
        .iter()
        .map(|r| r.map(|v| (v * 1e4).round() as i64))
        .collect();
    assert_eq!(distinct.len(), accel.len());
}

#[test]
fn hand_holds_the_reading_pose_with_tremor() {
    let mut m = model(Model::Hand);
    let (mut accel, mut gyro) = (Vec::new(), Vec::new());
    for _ in 0..500 {
        m.step(DT, 0.0, None);
        accel.push(m.accelerometer());
        gyro.push(m.gyroscope());
    }
    let average = mean(&accel);
    let pitch = average[1].atan2(average[2]).to_degrees();
    assert!(35.0 < pitch && pitch < 55.0, "{pitch}");
    let spread = (gyro.iter().map(|g| g[0] * g[0]).sum::<f64>() / gyro.len() as f64).sqrt();
    assert!(0.005 < spread && spread < 0.15, "{spread}");
}

#[test]
fn gravity_and_field_turn_together() {
    let mut m = model(Model::Walk);
    let world_dip = angle([0.0, 0.0, G], magnetic_field(55.75));
    for _ in 0..400 {
        m.step(DT, 1.3, Some(120.0));
    }
    let gravity = to_device(m.q, [0.0, 0.0, G]);
    let field = to_device(m.q, magnetic_field(55.75));
    assert!((angle(gravity, field) - world_dip).abs() < 1e-6);
    let strength = norm(magnetic_field(55.75));
    assert!(45.0 < strength && strength < 60.0);
    assert!((m.heading - 120.0).abs() < 1e-9);
}

#[test]
fn walk_counts_steps_and_shakes() {
    let mut m = model(Model::Auto);
    let mut accel = Vec::new();
    for _ in 0..500 {
        m.step(DT, 1.4, Some(0.0));
        accel.push(norm(m.accelerometer()));
    }
    assert_eq!(m.active(1.4), Model::Walk);
    assert!((m.steps as f64 - m.cal.step_hz * 10.0).abs() <= 2.0);
    let average = accel.iter().sum::<f64>() / accel.len() as f64;
    let spread =
        (accel.iter().map(|a| (a - average).powi(2)).sum::<f64>() / accel.len() as f64).sqrt();
    assert!(spread > 0.8, "{spread}");
}

#[test]
fn drive_follows_the_road() {
    let mut m = model(Model::Auto);
    for index in 0..500 {
        m.step(DT, 15.0, Some(90.0 + index as f64 * 0.05));
    }
    assert_eq!(m.active(15.0), Model::Drive);
    assert!((m.heading - (90.0 + 499.0 * 0.05)).abs() < 1e-6);
    let gravity = to_device(m.q, [0.0, 0.0, G]);
    let pitch = gravity[1].atan2(gravity[2]).to_degrees();
    assert!(65.0 < pitch && pitch < 85.0, "{pitch}");
}

#[test]
fn environment_readings() {
    let mut m = model(Model::Table);
    let pressure = pressure_hpa(150.0);
    assert!(993.0 < pressure && pressure < 997.0);
    assert!(m.light(3, 0) < 20.0 && 20.0 < m.light(13, 0));
}

#[test]
fn a_tick_is_cheap() {
    let mut m = model(Model::Walk);
    let started = std::time::Instant::now();
    for _ in 0..500 {
        m.step(DT, 1.2, Some(10.0));
        let _ = (m.accelerometer(), m.gyroscope(), m.magnetometer(55.0));
    }
    assert!(started.elapsed().as_secs_f64() / 500.0 < 0.002);
}

#[test]
fn a_call_raises_the_phone_to_the_ear() {
    let mut m = model(Model::Hand);
    m.cal.ear_tilt = 40.0;
    m.at_ear = true;
    let mut seconds_to_ear = None;
    for tick in 0..(4.0 / DT) as usize {
        m.step(DT, 0.0, None);
        if seconds_to_ear.is_none() && m.near(0.0) {
            seconds_to_ear = Some(tick as f64 * DT);
        }
    }
    let seconds = seconds_to_ear.unwrap_or(f64::NAN);
    assert!(0.3 < seconds && seconds < 2.0, "{seconds}");
    let samples: Vec<Vector> = (0..50).map(|_| m.accelerometer()).collect();
    let gravity = mean(&samples);
    assert!(
        gravity[0].abs() > 4.0 && gravity[1] > 5.0 && gravity[2].abs() < 3.0,
        "{gravity:?}"
    );
    assert!(m.describe(0.0).at_ear);
    m.at_ear = false;
    for _ in 0..(1.0 / DT) as usize {
        m.step(DT, 0.0, None);
    }
    assert!(!m.near(0.0));
}

#[test]
fn on_the_table_a_call_goes_over_the_speaker() {
    let mut m = model(Model::Table);
    m.at_ear = true;
    for _ in 0..(3.0 / DT) as usize {
        m.step(DT, 0.0, None);
    }
    assert!(!m.near(0.0));
}

#[test]
fn model_names_parse_and_report_in_lower_case() {
    for name in MODELS {
        let parsed: Model = name.parse().unwrap();
        assert_eq!(parsed.as_str(), name);
    }
    assert!("bike".parse::<Model>().is_err());
    let status = serde_json::to_value(model(Model::Walk).describe(0.0)).unwrap();
    assert_eq!(status["model"], "walk");
    assert_eq!(status["active"], "walk");
}
