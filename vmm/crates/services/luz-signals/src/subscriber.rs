// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What one device's SIM and modem carry (kept in its `network.json` as `subscriber`): identifiers random
//! within the operator's codes, the IMEI with the TAC of the Cuttlefish modem (an emulator of its class).

use serde::{Deserialize, Serialize};

use crate::operators::{Operator, RAT_ORDER};
use crate::random::{Rng, digits};

/// TAC of the Cuttlefish modem simulator.
pub const IMEI_TAC: &str = "86740002";

/// `2g` … `5g` → the generation's name, `None` for anything else.
pub fn rat_name(text: &str) -> Option<&'static str> {
    match text.to_lowercase().as_str() {
        "2g" => Some("gsm"),
        "3g" => Some("umts"),
        "4g" => Some("lte"),
        "5g" => Some("nr"),
        _ => None,
    }
}

fn rat_index(rat: &str) -> usize {
    RAT_ORDER.iter().position(|r| *r == rat).unwrap_or(0)
}

/// The Luhn check digit of `digits`.
pub fn luhn(digits: &str) -> char {
    let mut total = 0u32;
    for (index, ch) in digits.chars().rev().enumerate() {
        let value = ch.to_digit(10).unwrap_or(0) * if index % 2 == 0 { 2 } else { 1 };
        total += if value > 9 { value - 9 } else { value };
    }
    char::from(b'0' + ((10 - total % 10) % 10) as u8)
}

/// A random IMEI with the Cuttlefish TAC.
pub fn random_imei() -> String {
    let body = format!("{IMEI_TAC}{}", digits(6));
    let check = luhn(&body);
    format!("{body}{check}")
}

fn default_signal() -> i64 {
    75
}

/// One device's SIM and modem identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subscriber {
    pub mcc: String,
    pub mnc: String,
    pub country: String,
    pub long_name: String,
    pub short_name: String,
    pub rats: Vec<String>,
    /// The current maximum generation the device uses.
    pub rat: String,
    pub imsi: String,
    pub iccid: String,
    pub imei: String,
    pub area_code: String,
    pub cell_id: String,
    #[serde(default = "default_signal")]
    pub signal_percent: i64,
    /// IANA zone of NITZ; empty: the operator country's zone.
    #[serde(default)]
    pub timezone: String,
    /// The SIM's phone number (`+` and digits); empty: none, as on many SIMs.
    #[serde(default)]
    pub number: String,
}

impl Subscriber {
    /// MCC + MNC.
    pub fn numeric(&self) -> String {
        format!("{}{}", self.mcc, self.mnc)
    }

    /// A SIM of `operator`; `rat` (`2g` … `5g` or `gsm` … `nr`) capped by what the operator runs. Without
    /// a choice the phone is on 4G where the operator has it (5G only when asked).
    pub fn create(operator: &Operator, rat: Option<&str>) -> Subscriber {
        let mut rng = Rng::from_os();
        let rats: Vec<String> = RAT_ORDER
            .iter()
            .filter(|r| operator.rats.iter().any(|o| o == *r))
            .map(|r| r.to_string())
            .collect();
        let rat = choose_rat(&rats, rat.unwrap_or(""));
        let numeric = operator.numeric();
        let imsi: String = format!("{numeric}{}", digits(15))
            .chars()
            .take(15)
            .collect();
        let iccid_body: String = format!("89{numeric}{}", digits(19))
            .chars()
            .take(19)
            .collect();
        let check = luhn(&iccid_body);
        Subscriber {
            mcc: operator.mcc.clone(),
            mnc: operator.mnc.clone(),
            country: operator.country.clone(),
            long_name: operator.shown_name(),
            short_name: operator.short_name(),
            rats,
            rat,
            imsi,
            iccid: format!("{iccid_body}{check}"),
            imei: random_imei(),
            area_code: format!("{:04X}", rng.range(0x1000, 0xFFFE)),
            cell_id: format!("{:08X}", rng.range(0x10000, 0xFFF_FFFF)),
            signal_percent: rng.range(60, 85),
            timezone: String::new(),
            number: String::new(),
        }
    }

    /// No SIM card: a device without a mobile network keeps only the phone's own IMEI.
    pub fn absent(imei: &str) -> Subscriber {
        Subscriber {
            mcc: String::new(),
            mnc: String::new(),
            country: String::new(),
            long_name: String::new(),
            short_name: String::new(),
            rats: RAT_ORDER.iter().map(|r| r.to_string()).collect(),
            rat: "lte".to_string(),
            imsi: String::new(),
            iccid: String::new(),
            imei: imei.to_string(),
            area_code: String::new(),
            cell_id: String::new(),
            signal_percent: 0,
            timezone: String::new(),
            number: String::new(),
        }
    }
}

/// The wanted generation, or the best one the operator runs below it.
fn choose_rat(rats: &[String], asked: &str) -> String {
    let lower = asked.to_lowercase();
    let wanted = match rat_name(&lower) {
        Some(name) => name.to_string(),
        None if !lower.is_empty() => lower,
        None if rats.iter().any(|r| r == "lte") => "lte".to_string(),
        None => rats.last().cloned().unwrap_or_else(|| "lte".to_string()),
    };
    if rats.contains(&wanted) {
        return wanted;
    }
    let limit = RAT_ORDER.iter().position(|r| *r == wanted);
    rats.iter()
        .filter(|r| limit.is_some_and(|l| rat_index(r) <= l))
        .max_by_key(|r| rat_index(r))
        .or(rats.first())
        .cloned()
        .unwrap_or(wanted)
}
