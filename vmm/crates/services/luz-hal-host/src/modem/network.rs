// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Registration, operator names, radio generation, signal and network time (NITZ).

use std::time::SystemTime;

use luz_signals::Error;
use luz_signals::operators::RAT_ORDER;
use luz_signals::subscriber::rat_name;

use super::commands::{BAD_PARAMETER, argument, done, line, ok, parameters};
use super::events::Event;
use super::{HOME, State, UNREGISTERED};
use crate::clock::civil;
use crate::zones::{country_zone, zone_offset};

/// "Unknown" in `+CSQ`.
const UNKNOWN: i64 = 2_147_483_647;

/// ModemTechnology bit of a generation (`network_service.h`).
pub(crate) fn tech_bit(rat: &str) -> u32 {
    match rat {
        "gsm" => 1,
        "umts" => 1 << 1,
        "lte" => 1 << 5,
        "nr" => 1 << 6,
        _ => 0,
    }
}

/// `<AcT>` of 27.007.
fn access_technology(rat: &str) -> u32 {
    match rat {
        "gsm" => 3,
        "umts" => 6,
        "nr" => 11,
        _ => 7,
    }
}

fn rank(rat: &str) -> usize {
    RAT_ORDER.iter().position(|r| *r == rat).unwrap_or(0)
}

/// A `+COPS` field: the HAL reads up to the next comma or line end, quotes would stay in the name.
fn bare(text: &str) -> String {
    let cleaned = text.replace('"', "").replace([',', '\r'], " ");
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl State {
    pub(crate) fn registered(&self) -> bool {
        matches!(self.registration, HOME | 5)
    }

    fn location(&self) -> String {
        let access = access_technology(&self.current);
        let (area, cell) = (&self.sub.area_code, &self.sub.cell_id);
        format!(",\"{area}\",\"{cell}\",{access}")
    }

    /// The location when the mode asks for it and the phone is registered.
    fn location_for(&self, mode: u8) -> String {
        if mode == 2 && self.registered() {
            self.location()
        } else {
            String::new()
        }
    }

    pub(crate) fn set_registration(&mut self, state: u8) {
        self.registration = state;
        let mut lines = Vec::new();
        if self.voice_unsol != 0 {
            let location = self.location_for(self.voice_unsol);
            lines.push(format!("+CREG: {state}{location}"));
        }
        if self.data_unsol != 0 {
            let location = self.location_for(self.data_unsol);
            lines.push(format!("+CGREG: {state}{location}"));
            if matches!(self.current.as_str(), "lte" | "nr") {
                lines.push(format!("+CEREG: {state}{location}"));
            }
        }
        if !lines.is_empty() {
            self.outbox.push_back(lines);
        }
        if self.registered() {
            self.report_signal();
        }
        (self.log)(&format!(
            "modem: registration {state} on {} {}",
            self.sub.numeric(),
            self.current
        ));
    }

    /// Signal goes to the RIL as an unsolicited `+CSQ` (the Cuttlefish modem does the same).
    pub(crate) fn report_signal(&mut self) {
        if self.radio_on {
            let signal = self.signal();
            self.outbox.push_back(vec![signal]);
        }
    }

    /// A little natural drift of the signal while the phone sits in one place.
    pub(crate) fn drift(&mut self) {
        if self.registered() {
            let step = [-2, -1, 0, 0, 1, 2][self.rng.below(6) as usize];
            self.sub.signal_percent = (self.sub.signal_percent + step).clamp(35, 95);
            self.report_signal();
        }
    }

    pub(crate) fn signal(&mut self) -> String {
        let mut values = [UNKNOWN; 22];
        let percent = (self.sub.signal_percent + self.rng.range(-4, 4)).clamp(5, 100);
        if self.registered() {
            let level = 4 + 26 * percent / 100;
            let power = 140 - 96 * percent / 100;
            match self.current.as_str() {
                "gsm" => (values[0], values[1]) = (level, 99),
                "umts" => (values[14], values[15]) = (level, 99),
                "lte" => (values[7], values[8]) = (99, power),
                "nr" => values[16] = power,
                _ => {}
            }
        }
        format!("+CSQ: {}", values.map(|v| v.to_string()).join(","))
    }

    pub(crate) fn zone(&self) -> String {
        if self.sub.timezone.is_empty() {
            country_zone(&self.sub.country).to_string()
        } else {
            self.sub.timezone.clone()
        }
    }

    /// NITZ in the zone of the operator's country: `%CTZV: yy/MM/dd:hh:mm:ss±q:dst:Zone!Name`.
    pub(crate) fn network_time(&self, now: SystemTime) -> String {
        let zone = self.zone();
        let (offset, dst) = zone_offset(&zone, now);
        let t = civil(now, 0);
        let quarters = offset.div_euclid(900);
        let sign = if quarters >= 0 { '+' } else { '-' };
        format!(
            "%CTZV: {:02}/{:02}/{:02}:{:02}:{:02}:{:02}{sign}{}:{}:{}",
            t.year % 100,
            t.month,
            t.day,
            t.hour,
            t.minute,
            t.second,
            quarters.abs(),
            u8::from(dst),
            zone.replace('/', "!")
        )
    }

    /// The best generation the mask allows, up to the one the device was given.
    fn best_technology(&self, mask: u32) -> String {
        let limit = rank(&self.sub.rat);
        let allowed = self
            .sub
            .rats
            .iter()
            .rfind(|rat| tech_bit(rat) & mask != 0 && rank(rat) <= limit);
        allowed.unwrap_or(&self.current).clone()
    }

    pub(crate) fn set_rat(&mut self, asked: &str) -> Result<String, Error> {
        let rat = rat_name(asked).filter(|rat| self.sub.rats.iter().any(|r| r == rat));
        let rat = rat.ok_or_else(|| {
            Error::invalid(format!(
                "rat must be one of the operator's: {:?}",
                self.sub.rats
            ))
        })?;
        self.sub.rat = rat.to_string();
        self.current = self.best_technology(self.preferred_mask);
        self.set_registration(UNREGISTERED);
        self.after(0.5, Event::Register);
        Ok(self.current.clone())
    }

    pub(crate) fn cfun(&mut self, command: &str) -> Option<Vec<String>> {
        if command.ends_with('?') {
            return Some(ok([format!("+CFUN: {}", u8::from(self.radio_on))]));
        }
        match argument(command)?.split(',').next()?.trim() {
            "0" => {
                self.radio_on = false;
                self.set_registration(UNREGISTERED);
                if !self.calls.is_empty() {
                    self.calls.clear();
                    self.calls_changed();
                }
            }
            "1" => {
                self.radio_on = true;
                self.after(1.0, Event::Register);
            }
            _ => return Some(line("+CME ERROR: 4")),
        }
        Some(done())
    }

    pub(crate) fn creg(&mut self, command: &str) -> Option<Vec<String>> {
        if command.ends_with('?') {
            let location = self.location_for(self.voice_unsol);
            let (mode, state) = (self.voice_unsol, self.registration);
            return Some(ok([format!("+CREG: {mode},{state}{location}")]));
        }
        match argument(command)?.trim() {
            mode @ ("0" | "1" | "2") => self.voice_unsol = mode.parse().ok()?,
            _ => return Some(line(BAD_PARAMETER)),
        }
        Some(done())
    }

    pub(crate) fn cgreg(&mut self, command: &str) -> Option<Vec<String>> {
        let prefix = if command.contains("CEREG") {
            "+CEREG: "
        } else {
            "+CGREG: "
        };
        if command.ends_with('?') {
            let location = self.location_for(self.voice_unsol);
            let (mode, state) = (self.data_unsol, self.registration);
            return Some(ok([format!("{prefix}{mode},{state}{location}")]));
        }
        match argument(command)?.trim() {
            mode @ ("0" | "1" | "2") => self.data_unsol = mode.parse().ok()?,
            _ => return Some(line(BAD_PARAMETER)),
        }
        Some(done())
    }

    pub(crate) fn operator_names(&mut self) -> Vec<String> {
        if !self.radio_on || !self.sim_inserted {
            return line("+CME ERROR: 3");
        }
        ok([
            format!("+COPS: 0,0,{}", bare(&self.sub.long_name)),
            format!("+COPS: 0,1,{}", bare(&self.sub.short_name)),
            format!("+COPS: 0,2,{}", self.sub.numeric()),
        ])
    }

    pub(crate) fn cops(&mut self, command: &str) -> Option<Vec<String>> {
        if command.ends_with("=?") {
            if !self.sim_inserted {
                return Some(line("+CME ERROR: 30")); // no network service
            }
            let (long, short) = (bare(&self.sub.long_name), bare(&self.sub.short_name));
            let numeric = self.sub.numeric();
            return Some(ok([format!("+COPS: (2,{long},{short},{numeric})")]));
        }
        if command.ends_with('?') {
            if !self.radio_on || !self.sim_inserted {
                return Some(ok(["+COPS: 0,0,0".to_string()]));
            }
            let (mode, numeric) = (self.operator_mode, self.sub.numeric());
            return Some(ok([format!("+COPS: {mode},2,{numeric}")]));
        }
        let first = parameters(command)?.first().copied().unwrap_or("");
        self.operator_mode = first.parse().unwrap_or(0);
        if self.operator_mode == 2 {
            self.set_registration(UNREGISTERED);
        } else if self.radio_on {
            self.after(0.5, Event::Register);
        }
        Some(done())
    }

    pub(crate) fn ctec(&mut self, command: &str) -> Option<Vec<String>> {
        if command.ends_with("=?") {
            return Some(ok(["+CTEC: 0,1,5,6".to_string()]));
        }
        if command.ends_with('?') {
            let bit = tech_bit(&self.current);
            return Some(ok([format!("+CTEC: {bit},{:x}", self.preferred_mask)]));
        }
        if let Some(mask) = parameters(command)?.get(1) {
            match u32::from_str_radix(mask, 16) {
                Ok(mask) => self.preferred_mask = mask,
                Err(_) => return Some(line(BAD_PARAMETER)),
            }
        }
        let best = self.best_technology(self.preferred_mask);
        if best == self.current {
            return Some(ok(["+CTEC: DONE".to_string()]));
        }
        self.current = best;
        self.set_registration(UNREGISTERED);
        self.after(0.2, Event::Register);
        Some(ok([format!("+CTEC: {}", tech_bit(&self.current))]))
    }
}
