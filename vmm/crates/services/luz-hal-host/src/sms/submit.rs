// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! SMS-SUBMIT decoding: what the phone sends.

use luz_signals::Error;

use super::{UDHI, gsm, hex};

/// A message the phone sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submit {
    pub to: String,
    pub text: String,
    pub reference: u8,
    pub status_report: bool,
    /// `(reference, total, sequence)` of a part of a concatenated message.
    pub part: Option<(u16, u8, u8)>,
}

#[derive(Clone, Copy)]
enum Alphabet {
    Gsm,
    Ucs2,
    Octets,
}

fn alphabet(dcs: u8) -> Alphabet {
    match dcs & 0xF0 {
        0xC0 | 0xD0 => Alphabet::Gsm,
        0xE0 => Alphabet::Ucs2,
        0xF0 if dcs & 0x04 != 0 => Alphabet::Octets,
        0xF0 => Alphabet::Gsm,
        _ if dcs & 0x80 == 0 => match (dcs >> 2) & 0x03 {
            1 => Alphabet::Octets,
            2 => Alphabet::Ucs2,
            _ => Alphabet::Gsm,
        },
        _ => Alphabet::Octets,
    }
}

/// The concatenation element of a user data header (8-bit or 16-bit reference).
fn part_of(header: &[u8]) -> Option<(u16, u8, u8)> {
    let mut at = 1;
    let mut part = None;
    while at + 1 < header.len() {
        let (iei, size) = (header[at], usize::from(header[at + 1]));
        let value = header.get(at + 2..at + 2 + size)?;
        match (iei, value) {
            (0x00, &[reference, total, sequence]) => {
                part = Some((u16::from(reference), total, sequence));
            }
            (0x08, &[high, low, total, sequence]) => {
                part = Some((u16::from_be_bytes([high, low]), total, sequence));
            }
            _ => {}
        }
        at += 2 + size;
    }
    part
}

fn bytes_of(pdu: &str) -> Option<Vec<u8>> {
    let pdu = pdu.trim();
    if !pdu.is_ascii() || !pdu.len().is_multiple_of(2) {
        return None;
    }
    (0..pdu.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&pdu[i..i + 2], 16).ok())
        .collect()
}

fn decode(data: &[u8]) -> Option<Submit> {
    let start = 1 + usize::from(*data.first()?);
    let first = *data.get(start)?;
    if first & 0x03 != 0x01 {
        return None;
    }
    let reference = *data.get(start + 1)?;
    let (to, at) = gsm::decode_address(data, start + 2)?;
    let dcs = *data.get(at + 1)?;
    // PID, DCS, validity period.
    let at = at + 2 + [0, 7, 1, 7][usize::from((first >> 3) & 0x03)];
    let udl = usize::from(*data.get(at)?);
    let ud = &data[at + 1..];
    let header_size = if first & UDHI != 0 {
        usize::from(*ud.first()?) + 1
    } else {
        0
    };
    let body = ud.get(header_size..)?;
    let octets = &body[..udl.saturating_sub(header_size).min(body.len())];
    let text = match alphabet(dcs) {
        Alphabet::Gsm => {
            let fill = (7 - header_size * 8 % 7) % 7;
            let skip = (header_size * 8 + fill) / 7;
            let fill = if header_size == 0 { 0 } else { fill };
            gsm::text(&gsm::unpack(body, udl.saturating_sub(skip), fill))
        }
        Alphabet::Ucs2 => {
            let units: Vec<u16> = octets
                .chunks(2)
                .map(|p| u16::from_be_bytes([p[0], p.get(1).copied().unwrap_or(0)]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        Alphabet::Octets => hex(octets).to_lowercase(),
    };
    Some(Submit {
        to,
        text,
        reference,
        status_report: first & 0x20 != 0,
        part: part_of(&ud[..header_size.min(ud.len())]),
    })
}

/// Decodes the PDU line the radio HAL gives `AT+CMGS`.
pub fn decode_submit(pdu_hex: &str) -> Result<Submit, Error> {
    bytes_of(pdu_hex)
        .and_then(|data| decode(&data))
        .ok_or_else(|| Error::invalid("not an SMS-SUBMIT"))
}
