// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The SIM card: SIM IO answers of the Cuttlefish ICC profile (`data/iccprofile.xml`) with this subscriber's
//! ICCID, MNC length and phone number.

use std::collections::HashMap;

use luz_signals::Error;
use luz_signals::subscriber::Subscriber;

use super::commands::argument;

const USIM: &str = "3F007FFF";
const MF: &str = "3F00";
const MF_FILES: [&str; 3] = ["2FE2", "2F00", "2F05"];
const PROFILE: &str = include_str!("../../data/iccprofile.xml");

struct Entry {
    command: String,
    p: [String; 3],
    data: String,
    text: String,
}

/// The files of the card by `(path, file id)`.
pub struct SimCard {
    records: HashMap<(String, String), Vec<Entry>>,
}

/// Digits as semi-octets with the nibbles swapped, padded with `F` to `length` octets.
fn bcd_swapped(digits: &str, length: usize) -> String {
    let mut padded: Vec<char> = digits.chars().collect();
    padded.resize(padded.len().max(length * 2), 'F');
    padded[..length * 2]
        .chunks(2)
        .flat_map(|pair| [pair[1], pair[0]])
        .collect()
}

/// An EF_MSISDN record (TS 31.102 4.2.26): alpha identifier (unused), length of the BCD number, TON/NPI,
/// 10 octets of swapped BCD digits, capability and extension ids (unused). Empty number: an empty record.
pub fn msisdn_record(number: &str) -> String {
    let alpha = "FF".repeat(14);
    if number.is_empty() {
        return format!("{alpha}{alpha}");
    }
    let digits = number.trim_start_matches('+');
    let kind = if number.starts_with('+') { "91" } else { "81" };
    let length = 1 + digits.len().div_ceil(2);
    format!("{alpha}{length:02X}{kind}{}FFFF", bcd_swapped(digits, 10))
}

fn walk(
    node: roxmltree::Node<'_, '_>,
    path: &str,
    records: &mut HashMap<(String, String), Vec<Entry>>,
) {
    for child in node.children().filter(roxmltree::Node::is_element) {
        let tag = child.tag_name().name();
        let attribute = |node: roxmltree::Node<'_, '_>, name: &str| {
            node.attribute(name).unwrap_or("").to_string()
        };
        if matches!(tag, "MF" | "DF" | "ADF") && child.attribute("path").is_some() {
            let inner = format!("{path}{}", attribute(child, "path"));
            walk(child, &inner, records);
        } else if tag == "EF" {
            let entries = child
                .children()
                .filter(|c| c.has_tag_name("SIMIO"))
                .map(|io| Entry {
                    command: attribute(io, "cmd"),
                    p: ["p1", "p2", "p3"].map(|name| attribute(io, name)),
                    data: attribute(io, "data"),
                    text: io.text().unwrap_or("").trim().to_string(),
                })
                .collect();
            records.insert((path.to_string(), attribute(child, "id")), entries);
        }
    }
}

/// A parameter of `AT+CRSM`: decimal numbers as hex, anything else in capitals.
fn hex_parameter(text: &str) -> String {
    match text.parse::<u32>() {
        Ok(number) => format!("{number:X}"),
        Err(_) => text.to_uppercase(),
    }
}

fn not_found() -> Vec<String> {
    vec!["+CRSM: 106,130".to_string(), "OK".to_string()]
}

impl SimCard {
    pub fn new(subscriber: &Subscriber) -> Result<SimCard, Error> {
        let document = roxmltree::Document::parse(PROFILE)
            .map_err(|error| Error::invalid(format!("iccprofile.xml: {error}")))?;
        let mut records = HashMap::new();
        walk(document.root_element(), "", &mut records);
        let mut card = SimCard { records };
        let iccid = bcd_swapped(&subscriber.iccid, 10);
        card.set(MF, "2FE2", "B0", &format!("144,0,{iccid}"));
        let mnc_length = if subscriber.mnc.len() == 3 {
            "03"
        } else {
            "02"
        };
        card.set(USIM, "6FAD", "B0", &format!("144,0,000000{mnc_length}"));
        let msisdn = msisdn_record(&subscriber.number);
        card.set(USIM, "6F40", "B2", &format!("144,0,{msisdn}"));
        Ok(card)
    }

    fn set(&mut self, path: &str, file: &str, command: &str, text: &str) {
        let key = (path.to_string(), file.to_string());
        for entry in self.records.get_mut(&key).into_iter().flatten() {
            if entry.command == command {
                entry.text = text.to_string();
            }
        }
    }

    /// `AT+CRSM=<cmd>,<fileid>,<p1>,<p2>,<p3>[,<data>[,<path>]]` (numbers in decimal).
    pub fn io(&mut self, command: &str) -> Vec<String> {
        let parts: Vec<&str> = argument(command)
            .unwrap_or("")
            .split(',')
            .map(|p| p.trim().trim_matches('"'))
            .collect();
        if parts.len() < 5 {
            return not_found();
        }
        let command = hex_parameter(parts[0]);
        let mut file = format!("{:0>4}", hex_parameter(parts[1]));
        let p = [parts[2], parts[3], parts[4]].map(hex_parameter);
        let data = parts.get(5).copied().unwrap_or("");
        let mut path = match parts.get(6).filter(|path| !path.is_empty()) {
            Some(path) => path.to_uppercase(),
            None if MF_FILES.contains(&file.as_str()) => MF.to_string(),
            None => USIM.to_string(),
        };
        if file == "6F3A" && path == USIM {
            // EF_ADN lives in the phonebook.
            (file, path) = ("4F3A".to_string(), "3F007F105F3A".to_string());
        }
        let update = matches!(command.as_str(), "DC" | "D6");
        let found = self
            .records
            .get_mut(&(path, file))
            .into_iter()
            .flatten()
            .find(|e| (update || (e.command == command && e.data == data)) && e.p == p);
        match found {
            Some(entry) if update => {
                entry.text = format!("144,0,{data}");
                vec!["+CRSM: 144,0".to_string(), "OK".to_string()]
            }
            Some(entry) => vec![format!("+CRSM: {}", entry.text), "OK".to_string()],
            None => not_found(),
        }
    }
}
