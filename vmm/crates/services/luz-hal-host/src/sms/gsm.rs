// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The GSM 7-bit default alphabet, septet packing and the address field.

use luz_signals::Error;

/// The default alphabet by code (0x1B escapes to the extension table).
pub const BASIC: &str = concat!(
    "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞ\x1bÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?",
    "¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà"
);
const EXTENSION: [(char, u8); 10] = [
    ('\x0c', 0x0A),
    ('^', 0x14),
    ('{', 0x28),
    ('}', 0x29),
    ('\\', 0x2F),
    ('[', 0x3C),
    ('~', 0x3D),
    (']', 0x3E),
    ('|', 0x40),
    ('€', 0x65),
];
const ESC: u8 = 0x1B;
const ALPHANUMERIC_MAX: usize = 11;

/// Septets of each character in the default alphabet (two for the extension table), or `None`.
pub fn septets(text: &str) -> Option<Vec<Vec<u8>>> {
    text.chars()
        .map(|c| {
            let basic = BASIC.chars().position(|b| b == c);
            match basic.filter(|&code| code != usize::from(ESC)) {
                Some(code) => Some(vec![code as u8]),
                None => EXTENSION
                    .iter()
                    .find(|(known, _)| *known == c)
                    .map(|&(_, code)| vec![ESC, code]),
            }
        })
        .collect()
}

/// The text of septets; an unknown extension code is a space.
pub fn text(septets: &[u8]) -> String {
    let mut escaped = false;
    let mut out = String::new();
    for &code in septets {
        if escaped {
            let known = EXTENSION.iter().find(|(_, c)| *c == code);
            out.push(known.map_or(' ', |(c, _)| *c));
            escaped = false;
        } else if code == ESC {
            escaped = true;
        } else {
            out.extend(BASIC.chars().nth(usize::from(code & 0x7F)));
        }
    }
    out
}

/// Septets packed into octets, least significant bit first, after `fill_bits` zero bits.
pub fn pack(septets: &[u8], fill_bits: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut bits = fill_bits;
    let mut acc = 0u32;
    for &code in septets {
        acc |= u32::from(code & 0x7F) << bits;
        bits += 7;
        while bits >= 8 {
            out.push(acc as u8);
            acc >>= 8;
            bits -= 8;
        }
    }
    if bits > 0 {
        out.push(acc as u8);
    }
    out
}

/// `count` septets of `data` after `fill_bits` bits.
pub fn unpack(data: &[u8], count: usize, fill_bits: usize) -> Vec<u8> {
    let bit = |at: usize| data.get(at / 8).map_or(0, |byte| (byte >> (at % 8)) & 1);
    (0..count)
        .map(|index| {
            let start = fill_bits + 7 * index;
            (0..7).fold(0, |code, i| code | (bit(start + i) << i))
        })
        .collect()
}

/// A phone number: up to 20 digits with an optional leading `+`.
pub fn is_number(address: &str) -> bool {
    let body = address.strip_prefix('+').unwrap_or(address);
    (1..=20).contains(&body.len()) && body.bytes().all(|b| b.is_ascii_digit())
}

/// Digits as semi-octets with the nibbles swapped, padded with `F`.
fn swapped(digits: &str) -> Vec<u8> {
    let nibbles: Vec<u8> = digits
        .chars()
        .map(|c| c.to_digit(10).unwrap_or(0) as u8)
        .collect();
    nibbles
        .chunks(2)
        .map(|pair| (pair.get(1).copied().unwrap_or(0x0F) << 4) | pair[0])
        .collect()
}

/// Address field: length (digits, or semi-octets of an alphanumeric name), type, value.
pub fn encode_address(address: &str) -> Result<Vec<u8>, Error> {
    if is_number(address) {
        let digits = address.trim_start_matches('+');
        let kind = if address.starts_with('+') { 0x91 } else { 0x81 };
        let mut field = vec![digits.len() as u8, kind];
        field.extend(swapped(digits));
        return Ok(field);
    }
    let flat: Vec<u8> = septets(address).map_or_else(Vec::new, |s| s.concat());
    if flat.is_empty() || flat.len() > ALPHANUMERIC_MAX {
        return Err(Error::invalid(format!(
            "the sender is a number or a name of up to {ALPHANUMERIC_MAX} GSM characters"
        )));
    }
    let mut field = vec![(flat.len() * 7).div_ceil(4) as u8, 0xD0];
    field.extend(pack(&flat, 0));
    Ok(field)
}

/// The address at `at` and the position after it; `None` when the data ends early.
pub fn decode_address(data: &[u8], at: usize) -> Option<(String, usize)> {
    let length = usize::from(*data.get(at)?);
    let kind = *data.get(at + 1)?;
    let size = length.div_ceil(2);
    let end = at + 2 + size;
    let value = data.get((at + 2).min(data.len())..end.min(data.len()))?;
    let address = if kind & 0x70 == 0x50 {
        text(&unpack(value, length * 4 / 7, 0))
    } else {
        let plus = if kind & 0x70 == 0x10 { "+" } else { "" };
        let digits: String = value
            .iter()
            .flat_map(|byte| [byte & 0x0F, byte >> 4])
            .take(length)
            .map(|nibble| char::from_digit(u32::from(nibble), 16).unwrap_or('0'))
            .collect();
        format!("{plus}{}", digits.to_uppercase())
    };
    Some((address, end))
}
