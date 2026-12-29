// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! SMS PDUs (3GPP TS 23.040) for the modem simulator: SMS-DELIVER for incoming messages (GSM 7-bit when the
//! text fits it, else UCS-2; long text as concatenated parts), SMS-SUBMIT decoding, SMS-STATUS-REPORT.
//! PDUs are hex strings with the service centre address first (`00`: none), as the radio HAL passes them.

pub mod gsm;
mod submit;
#[cfg(test)]
pub(crate) mod tests;

use std::time::SystemTime;

use luz_signals::Error;
use luz_signals::random::Rng;

use crate::clock::{Civil, civil};

pub use submit::{Submit, decode_submit};

const SINGLE_SEPTETS: usize = 160;
const PART_SEPTETS: usize = 153;
const SINGLE_OCTETS: usize = 140;
const PART_OCTETS: usize = 134;
const MAX_PARTS: usize = 255;
/// SMS-DELIVER, no more messages waiting.
const DELIVER_FIRST_OCTET: u8 = 0x04;
/// The user data starts with a header.
pub const UDHI: u8 = 0x40;
const STATUS_REPORT_FIRST_OCTET: u8 = 0x06;

/// A service centre time stamp: local time and the zone offset in quarters of an hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub local: Civil,
    pub quarters: i64,
}

impl Stamp {
    /// The stamp of `at` in a zone `offset_seconds` from UTC.
    pub fn at(at: SystemTime, offset_seconds: i64) -> Stamp {
        Stamp {
            local: civil(at, offset_seconds),
            quarters: offset_seconds.div_euclid(900),
        }
    }

    fn bytes(&self) -> [u8; 7] {
        let t = &self.local;
        let semi = |value: u32| (((value % 10) << 4) | (value / 10)) as u8;
        let zone = semi(self.quarters.unsigned_abs() as u32);
        [
            semi((t.year % 100) as u32),
            semi(t.month),
            semi(t.day),
            semi(t.hour),
            semi(t.minute),
            semi(t.second),
            zone | if self.quarters < 0 { 0x08 } else { 0 },
        ]
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn split<T>(units: Vec<Vec<T>>, size: usize) -> Vec<Vec<Vec<T>>> {
    let mut parts = Vec::new();
    let mut current: Vec<Vec<T>> = Vec::new();
    let mut used = 0;
    for unit in units {
        if used + unit.len() > size {
            parts.push(std::mem::take(&mut current));
            used = 0;
        }
        used += unit.len();
        current.push(unit);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// The data coding scheme and the parts of `text` (each the flat septets or UTF-16 octets).
fn parts_of(text: &str) -> (u8, Vec<Vec<u8>>) {
    let (dcs, units, single, part) = match gsm::septets(text) {
        Some(septets) => (0x00, septets, SINGLE_SEPTETS, PART_SEPTETS),
        None => {
            let units = text
                .chars()
                .map(|c| {
                    let mut pair = [0u16; 2];
                    let units = c.encode_utf16(&mut pair);
                    units.iter().flat_map(|u| u.to_be_bytes()).collect()
                })
                .collect();
            (0x08, units, SINGLE_OCTETS, PART_OCTETS)
        }
    };
    let total: usize = units.iter().map(Vec::len).sum();
    let parts = if total <= single {
        vec![units]
    } else {
        split(units, part)
    };
    (dcs, parts.into_iter().map(|p| p.concat()).collect())
}

/// SMS-DELIVER PDUs of an incoming message, one per part. `reference` of a concatenated message is random
/// when not given.
pub fn deliver_pdus(
    sender: &str,
    text: &str,
    stamp: Stamp,
    reference: Option<u8>,
) -> Result<Vec<String>, Error> {
    if text.is_empty() {
        return Err(Error::invalid("the text is empty"));
    }
    let address = gsm::encode_address(sender)?;
    let (dcs, parts) = parts_of(text);
    if parts.len() > MAX_PARTS {
        return Err(Error::invalid("the text is too long"));
    }
    let reference = reference.unwrap_or_else(|| Rng::from_os().below(256) as u8);
    let count = parts.len() as u8;
    let mut pdus = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let header: Vec<u8> = if count > 1 {
            vec![5, 0x00, 3, reference, count, index as u8 + 1]
        } else {
            Vec::new()
        };
        let (udl, body) = if dcs == 0x00 {
            let fill = (7 - header.len() * 8 % 7) % 7;
            let udl = (header.len() * 8 + fill) / 7 + part.len();
            let fill = if header.is_empty() { 0 } else { fill };
            (udl, [header.as_slice(), &gsm::pack(part, fill)].concat())
        } else {
            (
                header.len() + part.len(),
                [header.as_slice(), part].concat(),
            )
        };
        let first = DELIVER_FIRST_OCTET | if header.is_empty() { 0 } else { UDHI };
        let mut pdu = vec![first];
        pdu.extend(&address);
        pdu.extend([0x00, dcs]);
        pdu.extend(stamp.bytes());
        pdu.push(udl as u8);
        pdu.extend(body);
        pdus.push(format!("00{}", hex(&pdu)));
    }
    Ok(pdus)
}

/// SMS-STATUS-REPORT: the message `reference` reached `recipient`.
pub fn status_report_pdu(
    reference: u8,
    recipient: &str,
    submitted: Stamp,
    delivered: Stamp,
) -> Result<String, Error> {
    let mut pdu = vec![STATUS_REPORT_FIRST_OCTET, reference];
    pdu.extend(gsm::encode_address(recipient)?);
    pdu.extend(submitted.bytes());
    pdu.extend(delivered.bytes());
    pdu.push(0);
    Ok(format!("00{}", hex(&pdu)))
}
