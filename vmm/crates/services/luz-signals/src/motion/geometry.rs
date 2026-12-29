// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Attitude math of the motion models: quaternions (device frame → East-North-Up world), poses, the
//! place's magnetic field and air pressure.

/// Standard gravity, m/s².
pub const G: f64 = 9.80665;
/// Equatorial field of the dipole, µT.
pub const EARTH_FIELD_UT: f64 = 30.0;
/// Sea-level pressure, hPa.
pub const SEA_LEVEL_HPA: f64 = 1013.25;
/// Pitch of the phone at the ear, degrees.
pub const EAR_PITCH_DEG: f64 = 80.0;

/// A vector `x, y, z`.
pub type Vector = [f64; 3];
/// A quaternion `w, x, y, z`.
pub type Quaternion = [f64; 4];

/// The Hamilton product `a · b`.
pub fn q_mul(a: Quaternion, b: Quaternion) -> Quaternion {
    let [aw, ax, ay, az] = a;
    let [bw, bx, by, bz] = b;
    [
        aw * bw - ax * bx - ay * by - az * bz,
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
    ]
}

/// `q` scaled to unit length.
pub fn q_norm(q: Quaternion) -> Quaternion {
    let mut n = q.iter().map(|c| c * c).sum::<f64>().sqrt();
    if n == 0.0 {
        n = 1.0;
    }
    [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
}

/// A rotation by `angle` radians about the unit `axis`.
pub fn q_axis(axis: Vector, angle: f64) -> Quaternion {
    let s = (angle / 2.0).sin();
    [(angle / 2.0).cos(), axis[0] * s, axis[1] * s, axis[2] * s]
}

/// The conjugate (the inverse of a unit quaternion).
pub fn q_conj(q: Quaternion) -> Quaternion {
    [q[0], -q[1], -q[2], -q[3]]
}

/// `v` (device frame) in the world frame.
pub fn rotate(q: Quaternion, v: Vector) -> Vector {
    let r = q_mul(q_mul(q, [0.0, v[0], v[1], v[2]]), q_conj(q));
    [r[1], r[2], r[3]]
}

/// `v` (world frame) in the device frame.
pub fn to_device(q: Quaternion, v: Vector) -> Vector {
    rotate(q_conj(q), v)
}

/// Flat on its back facing north, then top edge raised by `pitch`, rolled, turned to `heading`.
pub fn pose(heading_deg: f64, pitch_deg: f64, roll_deg: f64) -> Quaternion {
    let yaw = q_axis([0.0, 0.0, 1.0], -heading_deg.to_radians());
    let pitch = q_axis([1.0, 0.0, 0.0], pitch_deg.to_radians());
    let roll = q_axis([0.0, 1.0, 0.0], roll_deg.to_radians());
    q_norm(q_mul(yaw, q_mul(pitch, roll)))
}

/// Body rates that turn `q` toward `target` (proportional to the angle between them).
pub fn error_rates(q: Quaternion, target: Quaternion, gain: f64) -> Vector {
    let mut e = q_mul(q_conj(q), target);
    if e[0] < 0.0 {
        e = [-e[0], -e[1], -e[2], -e[3]];
    }
    [2.0 * gain * e[1], 2.0 * gain * e[2], 2.0 * gain * e[3]]
}

/// At the ear: nearly upright, the screen turned to the head (90° off the heading, the ear's side),
/// tilted in the screen plane so the bottom edge points to the mouth.
pub fn ear_pose(heading_deg: f64, tilt_deg: f64) -> Quaternion {
    let side = if tilt_deg >= 0.0 { 1.0 } else { -1.0 };
    let upright = pose(heading_deg + 90.0 * side, EAR_PITCH_DEG, 0.0);
    q_norm(q_mul(
        upright,
        q_axis([0.0, 0.0, 1.0], tilt_deg.to_radians()),
    ))
}

/// The rotation between two attitudes, degrees.
pub fn angle_deg(a: Quaternion, b: Quaternion) -> f64 {
    let w = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| x * y)
        .sum::<f64>()
        .abs();
    (2.0 * w.min(1.0).acos()).to_degrees()
}

/// World-frame field (µT, ENU) of a geocentric dipole at `latitude`.
pub fn magnetic_field(latitude: f64) -> Vector {
    let lat = latitude.to_radians();
    [
        0.0,
        EARTH_FIELD_UT * lat.cos(),
        -2.0 * EARTH_FIELD_UT * lat.sin(),
    ]
}

/// Air pressure (hPa) of the standard atmosphere at `altitude_m`.
pub fn pressure_hpa(altitude_m: f64) -> f64 {
    SEA_LEVEL_HPA * (1.0 - 2.25577e-5 * altitude_m).powf(5.25588)
}

/// The length of `v`.
pub fn norm(v: Vector) -> f64 {
    v.iter().map(|c| c * c).sum::<f64>().sqrt()
}
