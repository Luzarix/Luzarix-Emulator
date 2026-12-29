// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The SMS cases of `tests/runtime/test_telephony.py`.

use super::*;
use crate::clock::utc;

// 23.040 examples (dreamfabric.com/sms): an SMS-SUBMIT to +46708251358 and an SMS-DELIVER, "hellohello".
pub(crate) const SUBMIT: &str = "0011000B916407281553F80000AA0AE8329BFD4697D9EC37";
const HELLO_UD: &str = "0AE8329BFD4697D9EC37";

/// The stamp of 13:16:59 UTC in a zone two hours ahead.
fn stamp() -> Stamp {
    Stamp::at(utc(1999, 3, 29, 13, 16, 59), 7200)
}

/// `(first octet, dcs, udl, user data)` of one of our SMS-DELIVER PDUs.
fn user_data(pdu: &str) -> (u8, u8, usize, Vec<u8>) {
    let data: Vec<u8> = (0..pdu.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&pdu[i..i + 2], 16).unwrap())
        .collect();
    let at = 1 + usize::from(data[0]);
    let first = data[at];
    let at = at + 3 + usize::from(data[at + 1]).div_ceil(2);
    let dcs = data[at + 1];
    let at = at + 2 + 7;
    (first, dcs, usize::from(data[at]), data[at + 1..].to_vec())
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|p| u16::from_be_bytes([p[0], p[1]]))
        .collect();
    String::from_utf16(&units).unwrap()
}

#[test]
fn the_alphabet_has_128_codes() {
    assert_eq!(gsm::BASIC.chars().count(), 128);
    assert_eq!(gsm::BASIC.chars().nth(0x1B), Some('\x1b'));
}

#[test]
fn a_submit_is_decoded() {
    let message = decode_submit(SUBMIT).unwrap();
    assert_eq!(
        (
            message.to.as_str(),
            message.text.as_str(),
            message.reference,
            message.status_report
        ),
        ("+46708251358", "hellohello", 0, false)
    );
    for bad in ["00", "zz", "", "0004", "00110"] {
        assert!(decode_submit(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_delivery_matches_the_example() {
    let pdus = deliver_pdus("27838890001", "hellohello", stamp(), None).unwrap();
    let expected = format!("00040B817238880900F1000099309251619580{HELLO_UD}");
    assert_eq!(pdus, [expected]);
}

#[test]
fn ucs2_and_a_name_as_sender() {
    let pdu = &deliver_pdus("Google", "Привет", stamp(), None).unwrap()[0];
    let (_, dcs, udl, ud) = user_data(pdu);
    assert!(pdu.starts_with("00040BD0"));
    assert_eq!((dcs, udl), (0x08, 12));
    assert_eq!(hex(&ud), "041F04400438043204350442");
    let field = gsm::encode_address("Google").unwrap();
    assert_eq!(gsm::decode_address(&field, 0).unwrap().0, "Google");
}

#[test]
fn a_long_7bit_text_is_concatenated() {
    let letters: String = (0..200u8).map(|i| char::from(b'a' + i % 26)).collect();
    let text = format!("{letters}{{€}}");
    let pdus = deliver_pdus("+79001234567", &text, stamp(), Some(7)).unwrap();
    assert_eq!(pdus.len(), 2);
    let mut joined = Vec::new();
    for (index, pdu) in pdus.iter().enumerate() {
        let (first, dcs, udl, ud) = user_data(pdu);
        assert!(first & UDHI != 0 && dcs == 0 && udl <= 160);
        assert_eq!(ud[..6], [5, 0, 3, 7, 2, index as u8 + 1]);
        joined.extend(gsm::unpack(&ud[6..], udl - 7, 1));
    }
    assert_eq!(gsm::text(&joined), text);
}

#[test]
fn long_ucs2_keeps_surrogate_pairs() {
    let text = "Код 😀".repeat(30);
    let pdus = deliver_pdus("+79001234567", &text, stamp(), None).unwrap();
    assert!(pdus.len() > 1);
    let joined: String = pdus
        .iter()
        .map(|pdu| {
            let (_, dcs, udl, ud) = user_data(pdu);
            assert!(dcs == 0x08 && udl <= 140);
            utf16(&ud[6..udl]) // strict: no pair is cut
        })
        .collect();
    assert_eq!(joined, text);
}

#[test]
fn the_sender_is_a_number_or_a_short_name() {
    for sender in ["A very long sender", "Имя", ""] {
        assert!(deliver_pdus(sender, "x", stamp(), None).is_err());
    }
    assert!(deliver_pdus("Google", "", stamp(), None).is_err());
}

#[test]
fn a_status_report() {
    let when = Stamp::at(utc(2026, 12, 1, 8, 0, 0), 7200);
    let pdu = status_report_pdu(9, "+46708251358", when, when).unwrap();
    assert!(pdu.starts_with("0006090B916407281553F8") && pdu.ends_with("00"));
    let west = Stamp::at(utc(2026, 12, 1, 8, 0, 0), -5 * 3600);
    assert_eq!(west.bytes()[6], 0x0A); // 20 quarters, the sign bit
}

/// Output of `services/sms.py` for the same calls, byte for byte.
#[test]
fn the_pdus_of_the_python_runtime() {
    let when = Stamp::at(utc(2026, 12, 23, 12, 35, 7), -12_600);
    let long = "Hi {€} ".repeat(30);
    let expected = [
        "00440B919700214365F7000062213290507049A0050003C802019069D006B5296F5220641AB4416DCA9B140899066D509BF2260542A6411BD4A6BC49819069D006B5296F5220641AB4416DCA9B140899066D509BF2260542A6411BD4A6BC49819069D006B5296F5220641AB4416DCA9B140899066D509BF2260542A6411BD4A6BC49819069D006B5296F5220641AB4416DCA9B140899066D509BF2260542A641",
        "00440B919700214365F70000622132905070499A050003C8020236A84D79930221D3A00D6A53DEA440C8346883DA94372910320DDAA036E54D0A844C8336A84D79930221D3A00D6A53DEA440C8346883DA94372910320DDAA036E54D0A844C8336A84D79930221D3A00D6A53DEA440C8346883DA94372910320DDAA036E54D0A844C8336A84D79930221D3A00D6A53DEA440C8346883DA94372910",
    ];
    assert_eq!(
        deliver_pdus("+79001234567", &long, when, Some(200)).unwrap(),
        expected
    );
    let expected = [
        "004407D0C2B07B0D0008622132905070498C050003030201041A043E0434003A0020D83DDE000020041A043E0434003A0020D83DDE000020041A043E0434003A0020D83DDE000020041A043E0434003A0020D83DDE000020041A043E0434003A0020D83DDE000020041A043E0434003A0020D83DDE000020041A043E0434003A0020D83DDE000020041A043E0434003A0020D83DDE000020041A043E0434",
        "004407D0C2B07B0D00086221329050704940050003030202003A0020D83DDE000020041A043E0434003A0020D83DDE000020041A043E0434003A0020D83DDE000020041A043E0434003A0020D83DDE000020",
    ];
    let text = "Код: 😀 ".repeat(12);
    assert_eq!(
        deliver_pdus("Bank", &text, when, Some(3)).unwrap(),
        expected
    );
    assert_eq!(
        status_report_pdu(255, "89161234567", when, when).unwrap(),
        "0006FF0B819861214365F7622132905070496221329050704900"
    );
}
