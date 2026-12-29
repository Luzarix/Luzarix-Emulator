// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Which handler answers a command.

use super::State;

const NOT_SUPPORTED: &str = "+CME ERROR: 4";
pub(crate) const BAD_PARAMETER: &str = "+CME ERROR: 50";
/// SIM not inserted: the radio HAL reports the card absent.
const NO_SIM: &str = "+CME ERROR: 10";
/// What a modem without a SIM card refuses (prefixes of the command after `AT`).
const SIM_COMMANDS: [&str; 8] = [
    "+CPIN?", "+CIMI", "+CICCID", "+CNUM", "+CRSM=", "+CMGS=", "+CMGW=", "D",
];
/// Commands (the whole text after `AT`) that only get `OK`.
const ACCEPTED: [&str; 11] = [
    "E0Q0V1",
    "S0=0",
    "+CMEE=1",
    "+CMOD=0",
    "+CSSN=0,1",
    "+COLP=0",
    "+CMGF=0",
    "+CGEREP=1,0",
    "+CGQREQ=1",
    "+CGQMIN=1",
    "+WSOS=0",
];
/// Prefixes that only get `OK`.
const ACCEPTED_PREFIXES: [&str; 10] = [
    "+CSCS=", "+CCWA", "+CUSD", "%CPI", "%CSTAT", "+CCSS=", "+WRMP=", "+CSCB=", "+CSCA=", "+VTS=",
];
const NAMES_QUERY: &str = "+COPS=3,0;+COPS?;+COPS=3,1;+COPS?;+COPS=3,2;+COPS?";

/// `lines` followed by `OK`.
pub(crate) fn ok<const N: usize>(lines: [String; N]) -> Vec<String> {
    let mut answer: Vec<String> = lines.into();
    answer.push("OK".to_string());
    answer
}

pub(crate) fn done() -> Vec<String> {
    vec!["OK".to_string()]
}

pub(crate) fn line(text: &str) -> Vec<String> {
    vec![text.to_string()]
}

/// The text after the `=` of a command.
pub(crate) fn argument(command: &str) -> Option<&str> {
    command.split_once('=').map(|(_, rest)| rest)
}

/// The comma-separated parameters after `=`, without blanks and quotes.
pub(crate) fn parameters(command: &str) -> Option<Vec<&str>> {
    let parts = argument(command)?.split(',');
    Some(parts.map(|p| p.trim().trim_matches('"')).collect())
}

impl State {
    pub(crate) fn handle(&mut self, command: &str) -> Vec<String> {
        let at = command
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("AT"));
        let body = if at { &command[2..] } else { command };
        if !self.sim_inserted && SIM_COMMANDS.iter().any(|p| body.starts_with(p)) {
            return line(NO_SIM);
        }
        if let Some(answer) = self.exact(body) {
            return answer;
        }
        self.prefixed(body, command)
            .unwrap_or_else(|| line(BAD_PARAMETER))
    }

    /// Commands matched as a whole.
    fn exact(&mut self, body: &str) -> Option<Vec<String>> {
        if ACCEPTED.contains(&body) {
            return Some(done());
        }
        let fixed = |text: &str| Some(ok([text.to_string()]));
        match body {
            "+CPIN?" => fixed("+CPIN: READY"),
            "+CIMI" => fixed(&self.sub.imsi),
            "+CICCID" => fixed(&self.sub.iccid),
            "+CNUM" => Some(self.cnum()),
            "+CSQ" => Some(ok([self.signal()])),
            NAMES_QUERY => Some(self.operator_names()),
            "+CLCC" => Some(self.clcc()),
            "+CUSATD?" => fixed("+CUSATD: 0,1"),
            "+CSCA?" => fixed("+CSCA: \"\",145"),
            "+CCSS?" => fixed("+CCSS: 0"),
            "+WRMP?" => fixed("+WRMP: 0"),
            "+CLIP?" => fixed("+CLIP: 1,1"),
            "+CLIR?" => fixed("+CLIR: 0,0"),
            "+CSCB?" => fixed("+CSCB: 0,\"\",\"\""),
            "D*99***1#" => Some(self.enter_data("")),
            "A" => Some(self.answer()),
            "H" | "H0" => Some(self.reject()),
            _ => None,
        }
    }

    /// Commands matched by their start; `None`: a parameter is wrong.
    fn prefixed(&mut self, body: &str, command: &str) -> Option<Vec<String>> {
        let starts = |prefix: &str| body.starts_with(prefix);
        Some(match () {
            () if starts("+CFUN") => self.cfun(command)?,
            () if starts("+CREG") => self.creg(command)?,
            () if starts("+CGREG") || starts("+CEREG") => self.cgreg(command)?,
            () if starts("+COPS") => self.cops(command)?,
            () if starts("+CTEC") => self.ctec(command)?,
            () if starts("+CGSN") => self.cgsn(command),
            () if starts("+CRSM=") => self.sim.io(command),
            () if starts("+CLCK=") => self.clck(command)?,
            () if ACCEPTED_PREFIXES.iter().any(|p| starts(p)) || starts("+CLIR") => done(),
            () if starts("+CMUT") => self.cmut(command)?,
            () if starts("+CGDCONT") => self.cgdcont(command)?,
            () if starts("+CGACT") => self.cgact(command)?,
            () if starts("+CGDATA") => self.enter_data(command),
            () if starts("+CGCONTRDP") => self.cgcontrdp(command)?,
            () if starts("+CHLD=") => self.chld(command)?,
            () if starts("+CMGS=") || starts("+CMGW=") => line(super::messages::PROMPT),
            () if starts("+CNMA") => self.acknowledge(),
            () if starts("+CMGD=") => self.cmgd(command)?,
            () if starts("D") => self.dial(command),
            () => line(NOT_SUPPORTED),
        })
    }
}
