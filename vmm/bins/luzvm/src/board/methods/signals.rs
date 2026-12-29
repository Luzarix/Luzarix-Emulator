// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `sensor.*`, `gnss.location.set`, `battery.*`, `modem.sms.deliver`, `modem.call`: what the phone feels and hears.
//! Numbers are read as `f64`: an `f32` of the contract types would show its rounding in the guest.

use std::sync::Arc;

use luz_control::protocol::ErrorObject;
use luz_control::protocol::types::common::Empty;
use luz_control::protocol::types::signals::{CallParams, SmsParams};
use luz_control::server::MethodTable;
use luz_hal_host::battery::BatteryUpdate;
use luz_hal_host::gnss::PositionUpdate;
use serde::Deserialize;

use super::super::parts::Parts;
use super::network::modem;
use super::{invalid, service_error};

const LONGEST_NUMBER: usize = 32;
const LONGEST_MESSAGE: usize = 1600;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SensorValues {
    sensor: String,
    values: Vec<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Motion {
    model: String,
    #[serde(default)]
    heading_deg: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Location {
    latitude: f64,
    longitude: f64,
    altitude_m: Option<f64>,
    /// Taken for the contract; the board's receiver reports its own accuracy.
    #[serde(rename = "accuracy_m")]
    _accuracy_m: Option<f64>,
    speed_mps: Option<f64>,
    bearing_deg: Option<f64>,
    satellites: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Battery {
    level: Option<f64>,
    plugged: Option<String>,
    usage: Option<String>,
    auto: Option<bool>,
    temperature_c: Option<f64>,
}

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_params("sensor.set", move |params: SensorValues| {
        let set = device.sensors.set(&params.sensor, &params.values);
        set.map(|()| Empty {}).map_err(service_error)
    });
    let device = parts.clone();
    table.add_params("sensor.model.set", move |params: Motion| {
        let set = device.sensors.set_model(&params.model, params.heading_deg);
        set.map_err(service_error)
    });
    let device = parts.clone();
    table.add_plain("sensor.model.status", move || {
        Ok::<_, ErrorObject>(device.sensors.describe())
    });
    let device = parts.clone();
    table.add_params("gnss.location.set", move |params: Location| {
        locate(&device, &params)
    });
    let device = parts.clone();
    table.add_plain("battery.status", move || {
        Ok::<_, ErrorObject>(device.battery.describe())
    });
    let device = parts.clone();
    table.add_params("battery.set", move |params: Battery| {
        let update = BatteryUpdate {
            level: params.level,
            plugged: params.plugged,
            usage: params.usage,
            auto: params.auto,
            temperature: params.temperature_c,
        };
        device.battery.set(&update).map_err(service_error)
    });
    let device = parts.clone();
    table.add_params("modem.sms.deliver", move |params: SmsParams| {
        within("sender", &params.sender, LONGEST_NUMBER)?;
        within("text", &params.text, LONGEST_MESSAGE)?;
        let parts = modem(&device)?.deliver_sms(&params.sender, &params.text);
        parts.map(|_| Empty {}).map_err(service_error)
    });
    let device = parts.clone();
    table.add_params("modem.call", move |params: CallParams| {
        within("number", &params.number, LONGEST_NUMBER)?;
        let operation = serde_json::to_value(params.operation).unwrap_or_default();
        let operation = operation.as_str().unwrap_or_default();
        let done = modem(&device)?.remote_call(operation, &params.number);
        done.map(|()| Empty {}).map_err(service_error)
    });
}

fn within(name: &str, value: &str, longest: usize) -> Result<(), ErrorObject> {
    if (1..=longest).contains(&value.chars().count()) {
        return Ok(());
    }
    Err(invalid(format!("{name}: text of 1-{longest} characters")))
}

fn locate(parts: &Parts, params: &Location) -> Result<Empty, ErrorObject> {
    let (latitude, longitude) = (params.latitude, params.longitude);
    if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
        return Err(invalid("latitude / longitude out of range"));
    }
    parts.gnss.set(PositionUpdate {
        latitude: Some(latitude),
        longitude: Some(longitude),
        altitude_m: params.altitude_m,
        speed_mps: params.speed_mps,
        bearing_deg: params.bearing_deg,
        satellites: params.satellites.map(|count| count.clamp(4, 24)),
        hdop: None,
    });
    Ok(Empty {})
}
