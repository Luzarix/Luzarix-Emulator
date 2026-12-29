// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! SMS through the modem: incoming messages as `+CMT` PDUs, one part at a time after the phone's
//! acknowledgement; sent messages are accepted, traced and get a delivery report when asked.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant, SystemTime};

use luz_signals::Error;

use super::State;
use super::commands::{argument, done, line, ok};
use super::events::Event;
use crate::sms::{Stamp, Submit, decode_submit, deliver_pdus, status_report_pdu};
use crate::zones::zone_offset;

/// `+CMGS` / `+CMGW` wait for the PDU line.
pub(crate) const PROMPT: &str = "> ";
const ACKNOWLEDGE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(crate) struct Messages {
    /// Incoming PDUs not yet given to the phone.
    queue: VecDeque<String>,
    /// Until when the next part waits for `AT+CNMA`.
    waiting: Option<Instant>,
    reference: u8,
    stored: BTreeMap<u32, String>,
    /// Sent messages for the trace, not yet written.
    pub(crate) notes: Vec<String>,
    /// Parts of sent concatenated messages, by receiver and reference.
    parts: HashMap<(String, u16), BTreeMap<u8, String>>,
}

impl State {
    fn stamp(&self) -> Stamp {
        let now = SystemTime::now();
        Stamp::at(now, zone_offset(&self.zone(), now).0)
    }

    pub(crate) fn deliver_sms(&mut self, sender: &str, text: &str) -> Result<usize, Error> {
        let pdus = deliver_pdus(sender, text, self.stamp(), None)?;
        let count = pdus.len();
        self.messages.queue.extend(pdus);
        (self.log)(&format!("modem: sms from {sender}, {count} part(s)"));
        Ok(count)
    }

    /// Gives the phone the next part when it can take one.
    pub(crate) fn pump_messages(&mut self, now: Instant) {
        if self.messages.waiting.is_some_and(|until| now < until) {
            return;
        }
        if !self.registered() || !self.connected {
            return;
        }
        let Some(pdu) = self.messages.queue.pop_front() else {
            return;
        };
        let header = format!("+CMT: {}", pdu.len().saturating_sub(2) / 2);
        self.outbox.push_back(vec![header, pdu]);
        self.messages.waiting = Some(now + ACKNOWLEDGE_TIMEOUT);
    }

    pub(crate) fn acknowledge(&mut self) -> Vec<String> {
        self.messages.waiting = None;
        done()
    }

    pub(crate) fn cmgd(&mut self, command: &str) -> Option<Vec<String>> {
        let index = argument(command)?.split(',').next()?.trim().parse().ok()?;
        self.messages.stored.remove(&index);
        Some(done())
    }

    /// The PDU line after `AT+CMGS=` (send) or `AT+CMGW=` (store on the SIM).
    pub(crate) fn sms_line(&mut self, command: &str, text: &str) -> Vec<String> {
        if text.ends_with('\x1b') {
            return done(); // ESC cancels
        }
        let pdu = text.trim_end_matches('\x1a').trim();
        if command.to_uppercase().starts_with("AT+CMGW") {
            let last = self.messages.stored.keys().next_back();
            let index = last.map_or(1, |last| last + 1);
            self.messages.stored.insert(index, pdu.to_string());
            return ok([format!("+CMGW: {index}")]);
        }
        let Ok(message) = decode_submit(pdu) else {
            return line("+CMS ERROR: 304");
        };
        self.messages.reference = self.messages.reference % 255 + 1;
        let reference = self.messages.reference;
        if let Some(whole) = self.whole_text(&message) {
            // The trace gets the text; the caller's log only its length.
            let length = whole.chars().count();
            self.messages
                .notes
                .push(format!("to {}: {whole}", message.to));
            (self.log)(&format!(
                "modem: sms sent to {}, {length} chars",
                message.to
            ));
        }
        if message.status_report {
            let delay = self.rng.uniform(2.0, 6.0);
            let submitted = self.stamp();
            self.after(
                delay,
                Event::Report {
                    reference,
                    to: message.to,
                    submitted,
                },
            );
        }
        ok([format!("+CMGS: {reference}")])
    }

    pub(crate) fn report_delivery(&mut self, reference: u8, to: &str, submitted: Stamp) {
        let Ok(pdu) = status_report_pdu(reference, to, submitted, self.stamp()) else {
            return;
        };
        let header = format!("+CDS: {}", pdu.len().saturating_sub(2) / 2);
        self.outbox.push_back(vec![header, pdu]);
    }

    /// The whole text once every part of a concatenated message is in.
    fn whole_text(&mut self, message: &Submit) -> Option<String> {
        let Some((reference, total, sequence)) = message.part else {
            return Some(message.text.clone());
        };
        let key = (message.to.clone(), reference);
        let parts = self.messages.parts.entry(key.clone()).or_default();
        parts.insert(sequence, message.text.clone());
        if parts.len() < usize::from(total) {
            return None;
        }
        let parts = self.messages.parts.remove(&key)?;
        Some(parts.into_values().collect())
    }
}
