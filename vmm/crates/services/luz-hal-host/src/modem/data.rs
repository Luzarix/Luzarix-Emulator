// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The PDP context over the board's NIC (`buried_eth0`) and the small identity commands.

use super::State;
use super::commands::{argument, done, line, ok, parameters};

/// The addresses of the board's network (crosvm slirp).
const ADDRESS: &str = "10.0.2.15/24";
const GATEWAY: &str = "10.0.2.2";
const DNS: &str = "10.0.2.3";

pub(crate) struct Context {
    kind: String,
    apn: String,
    active: bool,
}

/// `lines` followed by `OK`.
fn all(mut lines: Vec<String>) -> Vec<String> {
    lines.push("OK".to_string());
    lines
}

impl State {
    pub(crate) fn cgdcont(&mut self, command: &str) -> Option<Vec<String>> {
        if command.ends_with('?') {
            let lines = self
                .pdp
                .iter()
                .map(|(cid, c)| format!("+CGDCONT: {cid},{},{},{ADDRESS},0,0", c.kind, c.apn));
            return Some(all(lines.collect()));
        }
        let parts: Vec<&str> = argument(command)?.split(',').map(str::trim).collect();
        let cid = parts.first()?.parse().ok()?;
        self.pdp.entry(cid).or_insert_with(|| Context {
            kind: parts.get(1).unwrap_or(&"\"IP\"").to_string(),
            apn: parts.get(2).unwrap_or(&"\"\"").to_string(),
            active: true,
        });
        Some(done())
    }

    pub(crate) fn cgact(&mut self, command: &str) -> Option<Vec<String>> {
        if command.ends_with('?') {
            let active = self.pdp.iter().filter(|(_, c)| c.active);
            return Some(all(active
                .map(|(cid, _)| format!("+CGACT: {cid},1"))
                .collect()));
        }
        let parts: Vec<&str> = argument(command)?.split(',').map(str::trim).collect();
        let cid = parts.get(1).and_then(|cid| cid.parse::<u32>().ok());
        if let Some(context) = cid.and_then(|cid| self.pdp.get_mut(&cid)) {
            context.active = parts[0] == "1";
        }
        Some(done())
    }

    pub(crate) fn enter_data(&mut self, command: &str) -> Vec<String> {
        let cid = argument(command)
            .and_then(|rest| rest.split(',').nth(1))
            .and_then(|cid| cid.trim().parse().ok())
            .unwrap_or(1u32);
        match self.pdp.get(&cid) {
            Some(context) if context.active => line("CONNECT"),
            _ => line("ERROR"),
        }
    }

    pub(crate) fn cgcontrdp(&mut self, command: &str) -> Option<Vec<String>> {
        let cid: u32 = match argument(command) {
            Some(rest) => rest.trim().parse().ok()?,
            None => 1,
        };
        let registered = self.registered();
        Some(match self.pdp.get(&cid) {
            Some(context) if context.active && registered => ok([format!(
                "+CGCONTRDP: {cid},5,{},{ADDRESS},{GATEWAY},{DNS}",
                context.apn
            )]),
            _ => line("+CME ERROR: 21"),
        })
    }

    pub(crate) fn cgsn(&mut self, command: &str) -> Vec<String> {
        let imei = &self.sub.imei;
        ok([match argument(command).map_or("1", str::trim) {
            "0" => format!("{imei}modem"),
            "2" => format!("{imei}01"),
            "3" => "01".to_string(),
            _ => imei.clone(),
        }])
    }

    pub(crate) fn clck(&mut self, command: &str) -> Option<Vec<String>> {
        Some(match parameters(command)?.get(1) {
            Some(&"2") => ok(["+CLCK: 0".to_string()]),
            _ => done(),
        })
    }

    /// `AT+CNUM`: the subscriber number (none: just `OK`).
    pub(crate) fn cnum(&mut self) -> Vec<String> {
        let number = &self.sub.number;
        if number.is_empty() {
            return done();
        }
        let kind = if number.starts_with('+') { 145 } else { 129 };
        ok([format!("+CNUM: \"\",\"{number}\",{kind}")])
    }
}
