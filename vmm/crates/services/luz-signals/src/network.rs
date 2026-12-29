// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Network choice of one device (the board has one NIC; the guest side is luzarix-agent `network.setup`).
//!
//! `device.json` may carry `network`: `{"mode": "wifi" | "mobile" | "none", "ssid": …, "mobile":
//! {"country": "RU", "operator": "25001", "rat": "4g", "number": "+79161234567"}}`. What a device got the
//! first time is kept in `network.json` in its folder, so its Wi-Fi name, its IMEI and its SIM stay the
//! same across starts. The SSID is exactly 8 letters and digits: `virt_wifi` of this board compares the
//! name with its fixed length.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::Error;
use crate::operators::{apn, find_operator};
use crate::random::Rng;
use crate::subscriber::{Subscriber, random_imei, rat_name};

/// The network modes.
pub const MODES: [&str; 3] = ["wifi", "mobile", "none"];
/// The SSID's fixed length.
pub const SSID_LENGTH: usize = 8;
const SSID_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// The device's network as `network.json` keeps it; other keys of the file are kept as they are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Network {
    pub mode: String,
    pub ssid: String,
    pub imei: String,
    /// What `device.json` asked for the mobile network.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile: Option<Value>,
    /// The SIM (mobile mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscriber: Option<Subscriber>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// A random SSID of [`SSID_LENGTH`] letters and digits.
pub fn random_ssid() -> String {
    let mut rng = Rng::from_os();
    (0..SSID_LENGTH)
        .map(|_| char::from(SSID_ALPHABET[rng.below(SSID_ALPHABET.len() as u64) as usize]))
        .collect()
}

/// An SSID `virt_wifi` takes: 8 letters, digits, `_` or `-`.
pub fn valid_ssid(ssid: Option<&Value>) -> bool {
    ssid.and_then(Value::as_str).is_some_and(|s| {
        s.chars().count() == SSID_LENGTH
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    })
}

fn read_object(path: &Path) -> Map<String, Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

/// The device's network: the stored choice, updated by what `device.json` asks for now (`requested`, the
/// `network` object of the spec); written back when it changed.
pub fn resolve(device_dir: &Path, requested: Option<&Value>) -> Result<Network, Error> {
    let path = device_dir.join("network.json");
    let stored = read_object(&path);
    let mut network = Map::new();
    network.insert("mode".into(), Value::from("wifi"));
    network.extend(stored.clone());
    if let Some(Value::Object(asked)) = requested {
        network.extend(
            asked
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.clone(), v.clone())),
        );
    }
    let mode = network.get("mode").and_then(Value::as_str).unwrap_or("");
    if !MODES.contains(&mode) {
        return Err(Error::invalid(format!(
            "network mode must be one of {MODES:?}"
        )));
    }
    let mode = mode.to_string();
    if !valid_ssid(network.get("ssid")) {
        let ssid = match stored.get("ssid") {
            Some(kept) if valid_ssid(Some(kept)) => kept.clone(),
            _ => Value::from(random_ssid()),
        };
        network.insert("ssid".into(), ssid);
    }
    let imei = device_imei(&stored);
    network.insert("imei".into(), Value::from(imei.clone()));
    if mode == "mobile" {
        let asked = network.get("mobile").cloned().unwrap_or(Value::Null);
        let kept = stored
            .get("subscriber")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let mut subscriber = choose_subscriber(&asked, kept)?;
        subscriber.imei = imei;
        let value = serde_json::to_value(&subscriber).map_err(|e| Error::invalid(e.to_string()))?;
        network.insert("subscriber".into(), value);
    }
    if network != stored {
        let text =
            serde_json::to_string_pretty(&network).map_err(|e| Error::invalid(e.to_string()))?;
        fs::write(&path, text + "\n")?;
    }
    serde_json::from_value(Value::Object(network)).map_err(|e| Error::invalid(e.to_string()))
}

/// The phone's IMEI: the same in every network mode and with any SIM (older devices kept it in the SIM's
/// record).
fn device_imei(stored: &Map<String, Value>) -> String {
    let own = stored
        .get("imei")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let sim = stored
        .get("subscriber")
        .and_then(|s| s.get("imei"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    own.or(sim).map(str::to_string).unwrap_or_else(random_imei)
}

fn text_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// The device's SIM: kept while the operator stays the same, a new one for another operator.
fn choose_subscriber(mobile: &Value, stored: Option<Subscriber>) -> Result<Subscriber, Error> {
    let code = text_of(mobile, "operator");
    let country = text_of(mobile, "country");
    let number = phone_number(mobile.get("number"))?;
    let rat = mobile.get("rat").map(|v| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    });
    if let Some(mut kept) = stored {
        let same_code = code.is_none_or(|c| c == kept.numeric());
        let same_country = country.is_none_or(|c| c.eq_ignore_ascii_case(&kept.country));
        if same_code && same_country {
            if let Some(name) = rat.as_deref().and_then(rat_name)
                && kept.rats.iter().any(|r| r == name)
            {
                kept.rat = name.to_string();
            }
            kept.number = number;
            return Ok(kept);
        }
    }
    let operator = find_operator(country, code)?;
    let mut created = Subscriber::create(&operator, rat.as_deref());
    created.number = number;
    Ok(created)
}

/// The SIM's number as given (separators dropped): `+` and 3-15 digits, or empty.
pub fn phone_number(value: Option<&Value>) -> Result<String, Error> {
    let raw = match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    let text: String = raw.chars().filter(|c| !" -().".contains(*c)).collect();
    if text.is_empty() {
        return Ok(text);
    }
    let digits = text.strip_prefix('+').unwrap_or(&text);
    let valid = !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && (3..=15).contains(&digits.len());
    if !valid {
        return Err(Error::invalid(format!(
            "phone number must be + and 3-15 digits: {raw:?}"
        )));
    }
    Ok(text)
}

/// Params of the agent's `network.setup` for this choice.
pub fn agent_params(network: &Network) -> Value {
    let mut params = Map::new();
    params.insert("mode".into(), Value::from(network.mode.clone()));
    if network.mode == "wifi" {
        params.insert("ssid".into(), Value::from(network.ssid.clone()));
    } else if let (true, Some(sub)) = (network.mode == "mobile", &network.subscriber) {
        params.insert("mcc".into(), Value::from(sub.mcc.clone()));
        params.insert("mnc".into(), Value::from(sub.mnc.clone()));
        params.insert("operator".into(), Value::from(sub.short_name.clone()));
        params.insert("apn".into(), Value::from(apn(&sub.numeric())));
    }
    Value::Object(params)
}
