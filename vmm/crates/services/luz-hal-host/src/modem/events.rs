// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The modem's state at its start and what happens later on its own.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant, SystemTime};

use luz_signals::Error;
use luz_signals::random::Rng;
use luz_signals::subscriber::Subscriber;

use super::{CallState, HOME, SimCard, State, UNREGISTERED, messages, network};
use crate::sms::Stamp;
use crate::wire::Log;

pub(crate) enum Event {
    Register,
    /// The call `serial` moves to `to` (`None`: ends) if it is still in one of `from`.
    Call {
        serial: u64,
        from: &'static [CallState],
        to: Option<CallState>,
    },
    /// The delivery report of a sent message.
    Report {
        reference: u8,
        to: String,
        submitted: Stamp,
    },
}

impl State {
    pub(crate) fn new(sub: Subscriber, log: Log, sim_inserted: bool) -> Result<State, Error> {
        let mut rng = Rng::from_os();
        let next_drift = Instant::now() + Duration::from_secs_f64(rng.uniform(20.0, 40.0));
        Ok(State {
            sim: SimCard::new(&sub)?,
            preferred_mask: sub.rats.iter().map(|rat| network::tech_bit(rat)).sum(),
            current: sub.rat.clone(),
            sub,
            sim_inserted,
            log,
            radio_on: false,
            registration: UNREGISTERED,
            voice_unsol: 0,
            data_unsol: 0,
            operator_mode: 0,
            pdp: BTreeMap::new(),
            calls: BTreeMap::new(),
            muted: false,
            serial: 0,
            messages: messages::Messages::default(),
            timers: Vec::new(),
            next_drift,
            connected: false,
            outbox: VecDeque::new(),
            rng,
        })
    }

    pub(crate) fn after(&mut self, seconds: f64, event: Event) {
        let due = Instant::now() + Duration::from_secs_f64(seconds);
        self.timers.push((due, event));
    }

    pub(crate) fn tick(&mut self, now: Instant) {
        while let Some(at) = self.timers.iter().position(|(due, _)| *due <= now) {
            let (_, event) = self.timers.remove(at);
            self.run(event);
        }
        if now >= self.next_drift {
            self.drift();
            self.next_drift = now + Duration::from_secs_f64(self.rng.uniform(20.0, 40.0));
        }
        self.pump_messages(now);
    }

    fn run(&mut self, event: Event) {
        match event {
            Event::Register => {
                if self.radio_on && self.sim_inserted {
                    self.set_registration(HOME);
                    // As a network does: what came at the connection is lost when Android's phone was not up yet.
                    let time = self.network_time(SystemTime::now());
                    self.outbox.push_back(vec![time]);
                }
            }
            Event::Call { serial, from, to } => self.move_call(serial, from, to),
            Event::Report {
                reference,
                to,
                submitted,
            } => self.report_delivery(reference, &to, submitted),
        }
    }
}
