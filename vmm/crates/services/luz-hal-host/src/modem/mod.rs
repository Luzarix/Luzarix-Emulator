// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The modem simulator: the host side of the guest RIL (Cuttlefish `reference-ril`, vsock 9600).
//!
//! Speaks the AT dialect of Cuttlefish `host/commands/modem_simulator` (Apache-2.0, `data/NOTICE.cuttlefish`)
//! as the guest radio HAL parses it: commands end with `\r`, every answer line ends with `\r`, unsolicited
//! lines go to the first channel, `+COPS` fields are bare, `%CTZV` carries the zone name with `!` for `/`.
//!
//! Every device has one: Android's phone process waits for the radio HAL. A device without a mobile network
//! has no SIM card (`sim_inserted` false, `Subscriber::absent`) and never registers. State changes collect
//! their unsolicited lines in an outbox that goes out before the answer of the command that caused them.

mod calls;
mod commands;
mod data;
mod events;
mod messages;
mod network;
mod phone;
mod serve;
mod sim;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime};

use luz_signals::Error;
use luz_signals::random::Rng;
use luz_signals::subscriber::Subscriber;

use crate::clock::civil;
use crate::wire::Log;

pub use calls::{Call, CallState};
pub use sim::{SimCard, msisdn_record};

/// The vsock port the RIL connects to.
pub const PORT: u32 = 9600;
const HOME: u8 = 1;
const UNREGISTERED: u8 = 0;

/// What a modem is built with besides its subscriber.
pub struct ModemOptions {
    pub log: Log,
    /// The AT trace file (`modem.log`), appended.
    pub trace: Option<PathBuf>,
    pub sim_inserted: bool,
}

pub(crate) struct State {
    sub: Subscriber,
    sim: SimCard,
    sim_inserted: bool,
    log: Log,
    radio_on: bool,
    registration: u8,
    voice_unsol: u8,
    data_unsol: u8,
    operator_mode: u32,
    preferred_mask: u32,
    current: String,
    pdp: BTreeMap<u32, data::Context>,
    calls: BTreeMap<u32, Call>,
    muted: bool,
    serial: u64,
    messages: messages::Messages,
    timers: Vec<(Instant, events::Event)>,
    next_drift: Instant,
    connected: bool,
    outbox: VecDeque<Vec<String>>,
    rng: Rng,
}

/// The channel unsolicited lines go to.
struct Radio {
    id: u64,
    writer: Box<dyn Write + Send>,
}

/// State and AT commands of one device's modem.
pub struct Modem {
    state: Mutex<State>,
    radio: Mutex<Option<Radio>>,
    trace: Mutex<Option<std::fs::File>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Answer lines as they go on the wire.
fn frame(lines: &[String]) -> Vec<u8> {
    let mut data = Vec::new();
    for line in lines.iter().filter(|line| !line.is_empty()) {
        data.extend_from_slice(line.as_bytes());
        if !line.ends_with('\r') {
            data.push(b'\r');
        }
    }
    data
}

impl Modem {
    pub fn new(subscriber: Subscriber, options: ModemOptions) -> Result<Modem, Error> {
        let trace = options.trace.and_then(|path| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()
        });
        let state = State::new(subscriber, options.log, options.sim_inserted)?;
        Ok(Modem {
            state: Mutex::new(state),
            radio: Mutex::new(None),
            trace: Mutex::new(trace),
        })
    }

    /// Runs `change` on the state and sends what it left in the outbox.
    fn with<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        let mut state = locked(&self.state);
        let result = change(&mut state);
        for sent in state.messages.notes.drain(..) {
            self.note("sms", &[sent]);
        }
        while let Some(lines) = state.outbox.pop_front() {
            let mut radio = locked(&self.radio);
            if let Some(radio) = radio.as_mut() {
                self.note("!", &lines);
                let _ = radio.writer.write_all(&frame(&lines));
            }
        }
        result
    }

    fn note(&self, direction: &str, lines: &[String]) {
        if let Some(file) = locked(&self.trace).as_mut() {
            let t = civil(SystemTime::now(), 0);
            let text = lines.join(" | ");
            let _ = writeln!(
                file,
                "{:02}:{:02}:{:02} {direction} {text}",
                t.hour, t.minute, t.second
            );
        }
    }

    /// Answers one command.
    pub fn handle(&self, command: &str) -> Vec<String> {
        self.with(|state| state.handle(command))
    }

    /// One line of a channel: a command, or the PDU an `AT+CMGS=` / `AT+CMGW=` prompt asked for. `pending`
    /// is the channel's command waiting for its PDU line.
    pub fn process(&self, pending: &mut String, line: &str) -> Vec<String> {
        if !pending.is_empty() {
            let command = std::mem::take(pending);
            return self.with(|state| state.sms_line(&command, line));
        }
        let answer = self.handle(line);
        if answer == [messages::PROMPT] {
            *pending = line.to_string();
        }
        answer
    }

    /// LVMP `modem.call`: what the other side of a call does.
    pub fn remote_call(&self, operation: &str, number: &str) -> Result<(), Error> {
        self.with(|state| state.remote_call(operation, number))
    }

    /// LVMP `modem.sms.deliver`: queues an incoming message; returns the number of parts.
    pub fn deliver_sms(&self, sender: &str, text: &str) -> Result<usize, Error> {
        self.with(|state| state.deliver_sms(sender, text))
    }

    /// LVMP `modem.signal.set`.
    pub fn set_signal(&self, percent: f64) -> Result<(), Error> {
        if !(0.0..=100.0).contains(&percent) {
            return Err(Error::invalid("percent must be 0-100"));
        }
        self.with(|state| state.sub.signal_percent = percent as i64);
        Ok(())
    }

    /// LVMP `modem.network.set` (`2g` … `5g`); returns the generation in use.
    pub fn set_rat(&self, rat: &str) -> Result<String, Error> {
        self.with(|state| state.set_rat(rat))
    }

    /// The generation in use (`gsm` … `nr`).
    pub fn current_rat(&self) -> String {
        self.with(|state| state.current.clone())
    }

    pub fn registered(&self) -> bool {
        self.with(|state| state.registered())
    }

    pub fn subscriber(&self) -> Subscriber {
        self.with(|state| state.sub.clone())
    }

    /// A call the user talks in or waits on with the phone at the ear (active, dialled, ringing out).
    pub fn in_voice_call(&self) -> bool {
        self.with(|state| state.in_voice_call())
    }

    /// Runs what is due at `now`: delayed changes, the signal's drift, the next incoming SMS part.
    pub fn tick(&self, now: Instant) {
        self.with(|state| state.tick(now));
    }
}
