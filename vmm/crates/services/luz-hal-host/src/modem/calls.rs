// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Calls: dialled ones ring and the other side answers after a few seconds; incoming ones and what the
//! other side does come from the host (LVMP `modem.call`). Every change is a `RING`, after which the RIL
//! reads `+CLCC`.

use luz_signals::{Error, ErrorKind};

use super::State;
use super::events::Event;
use crate::sms::gsm::is_number;

const OPERATIONS: [&str; 5] = ["incoming", "accept", "reject", "hold", "end"];
/// An unanswered incoming call ends (the caller gives up).
const RING_SECONDS: f64 = 45.0;

/// Call states of `+CLCC` (27.007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallState {
    Active,
    Held,
    Dialing,
    Alerting,
    Incoming,
    Waiting,
}

use CallState::{Active, Alerting, Dialing, Held, Incoming, Waiting};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub number: String,
    pub incoming: bool,
    pub state: CallState,
    pub serial: u64,
    pub multiparty: bool,
}

impl Call {
    /// `+CLCC: <index>,<dir>,<state>,<mode>,<mpty>,<number>,<type>`, the number bare as the HAL reads it.
    pub(crate) fn clcc(&self, index: u32) -> String {
        let kind = if self.number.starts_with('+') {
            145
        } else {
            129
        };
        format!(
            "+CLCC: {index},{},{},0,{},{},{kind}",
            u8::from(self.incoming),
            self.state as u8,
            u8::from(self.multiparty),
            self.number.trim_start_matches('+')
        )
    }
}

impl State {
    pub(crate) fn calls_changed(&mut self) {
        self.outbox.push_back(vec!["RING".to_string()]);
    }

    pub(crate) fn in_voice_call(&self) -> bool {
        self.any_call(&[Active, Dialing, Alerting])
    }

    pub(crate) fn any_call(&self, states: &[CallState]) -> bool {
        self.calls.values().any(|c| states.contains(&c.state))
    }

    pub(crate) fn add_call(&mut self, number: &str, incoming: bool, state: CallState) -> u64 {
        self.serial += 1;
        let index = (1..).find(|i| !self.calls.contains_key(i)).unwrap_or(1);
        let call = Call {
            number: number.to_string(),
            incoming,
            state,
            serial: self.serial,
            multiparty: false,
        };
        self.calls.insert(index, call);
        self.serial
    }

    pub(crate) fn move_call(&mut self, serial: u64, from: &[CallState], to: Option<CallState>) {
        let found = self
            .calls
            .iter()
            .find(|(_, c)| c.serial == serial && from.contains(&c.state));
        let Some(index) = found.map(|(index, _)| *index) else {
            return;
        };
        match (to, self.calls.get_mut(&index)) {
            (Some(state), Some(call)) => call.state = state,
            _ => {
                self.calls.remove(&index);
            }
        }
        self.calls_changed();
    }

    pub(crate) fn remote_call(&mut self, operation: &str, number: &str) -> Result<(), Error> {
        if !OPERATIONS.contains(&operation) {
            return Err(Error::invalid(format!(
                "operation must be one of {OPERATIONS:?}"
            )));
        }
        if !is_number(number) {
            return Err(Error::invalid("number: digits with an optional leading +"));
        }
        if operation == "incoming" {
            self.ring_in(number)?;
        } else {
            self.other_side(operation, number)?;
        }
        self.calls_changed();
        (self.log)(&format!("modem: call {operation} {number}"));
        Ok(())
    }

    fn ring_in(&mut self, number: &str) -> Result<(), Error> {
        if !self.registered() {
            return Err(Error::state("the phone is not registered on the network"));
        }
        if self.any_call(&[Incoming, Waiting]) {
            return Err(Error::new(
                ErrorKind::Busy,
                "another incoming call is ringing",
            ));
        }
        let busy = self.any_call(&[Active, Held, Dialing, Alerting]);
        let serial = self.add_call(number, true, if busy { Waiting } else { Incoming });
        self.after(
            RING_SECONDS,
            Event::Call {
                serial,
                from: &[Incoming, Waiting],
                to: None,
            },
        );
        Ok(())
    }

    fn other_side(&mut self, operation: &str, number: &str) -> Result<(), Error> {
        let digits = number.trim_start_matches('+');
        let found = self
            .calls
            .iter_mut()
            .find(|(_, c)| c.number.trim_start_matches('+') == digits);
        let Some((&index, call)) = found else {
            let message = format!("no call with {number}");
            return Err(Error::new(ErrorKind::NotFound, message));
        };
        match operation {
            "accept" => {
                if call.incoming || !matches!(call.state, Dialing | Alerting) {
                    return Err(Error::state(
                        "accept is for a dialled call that has not been answered",
                    ));
                }
                call.state = Active;
            }
            "reject" => {
                if matches!(call.state, Active | Held) {
                    return Err(Error::state("the call is already answered; use end"));
                }
                self.calls.remove(&index);
            }
            "hold" => {
                call.state = match call.state {
                    Active => Held,
                    Held => Active,
                    _ => return Err(Error::state("hold is for an answered call")),
                };
            }
            _ => {
                self.calls.remove(&index);
            }
        }
        Ok(())
    }
}
