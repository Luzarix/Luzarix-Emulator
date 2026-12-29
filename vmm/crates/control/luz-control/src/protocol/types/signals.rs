// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `gnss.*`, `sensor.*`, `modem.*`, `battery.*`: the signals of the board.
//!
//! lvmp 1.0: what `DeviceControl` of the engine needs. lvmp 1.1 (stage A5, ADR 0004): motion models
//! (`sensor.model.*`), the battery and its charge model (`battery.*`), the mobile network's signal and
//! generation (`modem.signal.set`, `modem.network.set`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Params of `gnss.location.set`: one location, reported by the device until the next one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GnssLocation {
    #[schemars(range(min = -90.0, max = 90.0))]
    pub latitude: f64,
    #[schemars(range(min = -180.0, max = 180.0))]
    pub longitude: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altitude_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0))]
    pub accuracy_m: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0))]
    pub speed_mps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 360.0))]
    pub bearing_deg: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 64))]
    pub satellites: Option<u8>,
}

/// Hardware sensors of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SensorKind {
    Accelerometer,
    Gyroscope,
    Magnetometer,
    Light,
    Proximity,
    Pressure,
    Humidity,
    AmbientTemperature,
    /// lvmp 1.1.
    AccelerometerUncalibrated,
    /// lvmp 1.1.
    GyroscopeUncalibrated,
    /// lvmp 1.1.
    MagnetometerUncalibrated,
}

/// Params of `sensor.set`: raw values in Android units, as many as the sensor has axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SensorValues {
    pub sensor: SensorKind,
    #[schemars(length(min = 1, max = 6))]
    pub values: Vec<f32>,
}

/// Params of `modem.sms.deliver`: an incoming SMS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SmsParams {
    #[schemars(length(min = 1, max = 32))]
    pub sender: String,
    #[schemars(length(min = 1, max = 1600))]
    pub text: String,
}

/// Operation on a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CallOperation {
    Incoming,
    Accept,
    Reject,
    Hold,
    End,
}

/// How the device moves: one body pose drives accelerometer, gyroscope and magnetometer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MotionModel {
    /// Follows the GNSS speed: still in the hand, walking, driving.
    Auto,
    Table,
    Hand,
    Walk,
    Drive,
}

/// Params of `sensor.model.set`; sensors pinned by `sensor.set` are released.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MotionParams {
    pub model: MotionModel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 360.0))]
    pub heading_deg: Option<f32>,
}

/// Result of `sensor.model.set` and `sensor.model.status`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MotionState {
    pub model: MotionModel,
    /// The model in effect (`auto` resolved by the GNSS speed).
    pub active: MotionModel,
    pub heading_deg: f32,
    /// Gravity in the device frame, m/s².
    pub gravity: [f32; 3],
    pub steps: u32,
    /// In a call with the phone in the hand: it is at the ear (proximity near, light covered).
    #[serde(default)]
    pub at_ear: bool,
    /// Sensors held at values given by `sensor.set`.
    pub pinned: Vec<SensorKind>,
    /// Rate the host feeds the motion sensors at.
    pub rate_hz: f32,
}

/// Charger of the battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Plugged {
    None,
    Ac,
}

/// How hard the phone is used: the discharge rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BatteryUsage {
    Idle,
    Active,
    Heavy,
    /// Follows the screen: on — active, off — idle (the default).
    Auto,
}

/// Charging state as Android reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BatteryStatus {
    Charging,
    Discharging,
    Full,
    NotCharging,
}

/// Params of `battery.set`: unset members stay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatteryParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 100.0))]
    pub level: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugged: Option<Plugged>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<BatteryUsage>,
    /// The automatic user: plugs the phone in at 15-25 %, takes it off a while after it is full.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = -20.0, max = 70.0))]
    pub temperature_c: Option<f32>,
}

/// Result of `battery.status` and `battery.set`: the charge model's state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatteryState {
    #[schemars(range(max = 100))]
    pub level: u8,
    pub status: BatteryStatus,
    pub plugged: Plugged,
    pub usage: BatteryUsage,
    pub auto: bool,
    pub temperature_c: f32,
    pub voltage_mv: u32,
    /// Positive while charging.
    pub current_ma: i32,
    pub full_mah: u32,
    pub design_mah: u32,
    pub cycle_count: u32,
}

/// Params of `modem.signal.set`: the received signal as a share of the operator's range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalParams {
    #[schemars(range(min = 0.0, max = 100.0))]
    pub percent: f32,
}

/// Mobile network generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Generation {
    #[serde(rename = "2g")]
    G2,
    #[serde(rename = "3g")]
    G3,
    #[serde(rename = "4g")]
    G4,
    #[serde(rename = "5g")]
    G5,
}

/// Params of `modem.network.set`: the highest generation the phone uses (capped by the operator).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetworkGenerationParams {
    pub rat: Generation,
}

/// Result of `modem.network.set`: the radio technology in use (`gsm`, `umts`, `lte`, `nr`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetworkGenerationResult {
    #[schemars(length(min = 1, max = 8))]
    pub rat: String,
}

/// Params of `modem.call`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CallParams {
    pub operation: CallOperation,
    #[schemars(length(min = 1, max = 32))]
    pub number: String,
}
