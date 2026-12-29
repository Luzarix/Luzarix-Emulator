// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the phone does with calls: dial, answer, reject, hold and conference (`ATD`, `ATA`, `ATH`,
//! `AT+CHLD`, `AT+CLCC`, `AT+CMUT`).

use super::commands::{argument, done, line, ok};
use super::events::Event;
use super::{Call, CallState, State};

use CallState::{Active, Alerting, Dialing, Held, Incoming, Waiting};

impl State {
    /// `ATD<number>[I|i][G|g];`: the other side rings, then answers.
    pub(crate) fn dial(&mut self, command: &str) -> Vec<String> {
        let number = command.get(3..).unwrap_or("").trim_end_matches(';');
        let number = number.split('@').next().unwrap_or("");
        let number = number.trim_end_matches(['I', 'i', 'G', 'g']);
        let dialable = |c: char| c.is_ascii_digit() || "+*#".contains(c);
        if number.is_empty() || !number.chars().all(dialable) {
            return line("+CME ERROR: 50");
        }
        if !self.registered() {
            return line("+CME ERROR: 30");
        }
        let serial = self.add_call(number, false, Dialing);
        let ringing = self.rng.uniform(1.0, 2.0);
        self.after(
            ringing,
            Event::Call {
                serial,
                from: &[Dialing],
                to: Some(Alerting),
            },
        );
        let answered = self.rng.uniform(6.0, 10.0);
        self.after(
            answered,
            Event::Call {
                serial,
                from: &[Dialing, Alerting],
                to: Some(Active),
            },
        );
        self.calls_changed();
        done()
    }

    fn move_all(&mut self, from: CallState, to: CallState) {
        for call in self.calls.values_mut().filter(|c| c.state == from) {
            call.state = to;
        }
    }

    fn first_in(&self, states: &[CallState]) -> Option<u32> {
        let found = self.calls.iter().find(|(_, c)| states.contains(&c.state));
        found.map(|(index, _)| *index)
    }

    fn release(&mut self, states: &[CallState]) {
        self.calls.retain(|_, c| !states.contains(&c.state));
    }

    /// `ATA`: the ringing call becomes active, an active one goes on hold.
    pub(crate) fn answer(&mut self) -> Vec<String> {
        let Some(ringing) = self.first_in(&[Incoming, Waiting]) else {
            return line("NO CARRIER");
        };
        self.move_all(Active, Held);
        if let Some(call) = self.calls.get_mut(&ringing) {
            call.state = Active;
        }
        self.calls_changed();
        done()
    }

    /// `ATH` (the HAL's reject): ends the ringing calls.
    pub(crate) fn reject(&mut self) -> Vec<String> {
        self.release(&[Incoming, Waiting]);
        self.calls_changed();
        done()
    }

    /// `AT+CHLD=<n>[<index>]` (27.007 call hold and multiparty).
    pub(crate) fn chld(&mut self, command: &str) -> Option<Vec<String>> {
        let text = argument(command)?.trim();
        if text == "?" {
            return Some(ok(["+CHLD: (0,1,1x,2,2x,3,4)".to_string()]));
        }
        let n = text.get(..1)?.parse::<u8>().ok()?;
        let index = match text.get(1..)? {
            "" => None,
            rest => Some(rest.parse::<u32>().ok()?),
        };
        match (n, index) {
            // Release held calls or reject the waiting one.
            (0, _) => self.release(&[Held, Waiting, Incoming]),
            // Release active calls, take the waiting or held ones.
            (1, None) => {
                self.release(&[Active]);
                match self.first_in(&[Waiting, Incoming]) {
                    Some(waiting) => self.activate(waiting),
                    None => self.move_all(Held, Active),
                }
            }
            (1, Some(index)) => {
                self.calls.remove(&index);
            }
            (2, None) => self.swap(),
            (2, Some(index)) => {
                if !self.calls.contains_key(&index) {
                    return Some(line("+CME ERROR: 22"));
                }
                self.talk_privately(index);
            }
            (3, _) => self.conference(),
            // Explicit transfer: the parties stay, the phone leaves.
            (4, _) => self.release(&[Active, Held, Alerting]),
            _ => return Some(line("+CME ERROR: 3")),
        }
        self.calls_changed();
        Some(done())
    }

    fn activate(&mut self, index: u32) {
        if let Some(call) = self.calls.get_mut(&index) {
            call.state = Active;
        }
    }

    /// Active calls on hold, the waiting or held ones active.
    fn swap(&mut self) {
        let waiting = self.first_in(&[Waiting, Incoming]);
        let held: Vec<u32> = self
            .calls
            .iter()
            .filter(|(_, c)| c.state == Held)
            .map(|(i, _)| *i)
            .collect();
        self.move_all(Active, Held);
        match waiting {
            Some(index) => self.activate(index),
            None => held.into_iter().for_each(|index| self.activate(index)),
        }
    }

    /// A private talk with one party of a conference.
    fn talk_privately(&mut self, index: u32) {
        for (i, call) in &mut self.calls {
            if matches!(call.state, Active | Held) {
                call.state = if *i == index { Active } else { Held };
                call.multiparty = *i != index && call.multiparty;
            }
        }
    }

    /// Held calls join the active ones.
    fn conference(&mut self) {
        let joinable = |c: &Call| matches!(c.state, Active | Held);
        let many = self.calls.values().filter(|c| joinable(c)).count() > 1;
        for call in self.calls.values_mut().filter(|c| joinable(c)) {
            call.state = Active;
            call.multiparty = many;
        }
    }

    pub(crate) fn clcc(&mut self) -> Vec<String> {
        let mut answer: Vec<String> = self.calls.iter().map(|(i, c)| c.clcc(*i)).collect();
        answer.push("OK".to_string());
        answer
    }

    pub(crate) fn cmut(&mut self, command: &str) -> Option<Vec<String>> {
        if command.ends_with('?') {
            return Some(ok([format!("+CMUT: {}", u8::from(self.muted))]));
        }
        self.muted = argument(command)?.trim() == "1";
        Some(done())
    }
}
