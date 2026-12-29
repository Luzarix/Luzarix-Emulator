// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The modem cases of `tests/runtime/test_telephony.py` and `test_network.py`.

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use luz_signals::ErrorKind;
use luz_signals::operators::find_operator;
use luz_signals::subscriber::Subscriber;

use super::{CallState, HOME, Modem, ModemOptions, SimCard, msisdn_record};
use crate::clock::utc;
use crate::sms::tests::SUBMIT;
use crate::wire::quiet;

#[derive(Clone, Default)]
struct Pipe(Arc<Mutex<Vec<u8>>>);

impl Write for Pipe {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Pipe {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

fn megafon() -> Subscriber {
    Subscriber::create(&find_operator(None, Some("25002")).unwrap(), Some("4g"))
}

fn build(subscriber: Subscriber, sim_inserted: bool) -> Modem {
    let options = ModemOptions {
        log: quiet(),
        trace: None,
        sim_inserted,
    };
    Modem::new(subscriber, options).unwrap()
}

/// A registered modem.
fn modem() -> Modem {
    let modem = build(megafon(), true);
    modem.with(|state| (state.radio_on, state.registration) = (true, HOME));
    modem
}

fn states(modem: &Modem) -> Vec<(u32, CallState)> {
    modem.with(|state| state.calls.iter().map(|(i, c)| (*i, c.state)).collect())
}

fn later(seconds: u64) -> Instant {
    Instant::now() + Duration::from_secs(seconds)
}

#[test]
fn sim_and_operator_answers() {
    let modem = modem();
    assert_eq!(modem.handle("AT+CPIN?"), ["+CPIN: READY", "OK"]);
    let imsi = modem.subscriber().imsi;
    assert_eq!(modem.handle("AT+CIMI"), [imsi.as_str(), "OK"]);
    assert_eq!(
        modem.handle("AT+COPS=3,0;+COPS?;+COPS=3,1;+COPS?;+COPS=3,2;+COPS?"),
        [
            "+COPS: 0,0,MegaFon",
            "+COPS: 0,1,MegaFon",
            "+COPS: 0,2,25002",
            "OK"
        ]
    );
    assert_eq!(
        modem.handle("AT+COPS=?")[0],
        "+COPS: (2,MegaFon,MegaFon,25002)"
    );
    assert_eq!(modem.handle("AT+NOSUCH"), ["+CME ERROR: 4"]);
    assert_eq!(modem.handle("AT+CREG=x"), ["+CME ERROR: 50"]);
}

#[test]
fn a_modem_without_a_sim_card_never_registers() {
    let modem = build(Subscriber::absent("867400021234565"), false);
    for command in [
        "AT+CPIN?",
        "AT+CIMI",
        "AT+CICCID",
        "AT+CNUM",
        "AT+CRSM=176,12258,0,0,10",
        "ATD+79161234567;",
    ] {
        assert_eq!(modem.handle(command), ["+CME ERROR: 10"]);
    }
    assert_eq!(modem.handle("AT+CFUN=1"), ["OK"]);
    modem.tick(later(2));
    assert!(!modem.registered());
    assert_eq!(modem.handle("AT+CREG?"), ["+CREG: 0,0", "OK"]);
    assert_eq!(modem.handle("AT+COPS?"), ["+COPS: 0,0,0", "OK"]);
    assert_eq!(modem.handle("AT+CGSN"), ["867400021234565", "OK"]);
}

#[test]
fn radio_on_registers_and_reports() {
    let modem = build(megafon(), true);
    let pipe = Pipe::default();
    assert!(modem.attach(1, Box::new(pipe.clone())).is_none());
    assert!(pipe.text().starts_with("%CTZV: ") && pipe.text().contains(":0:Europe!Moscow\r"));
    assert_eq!(modem.handle("AT+CREG=2"), ["OK"]);
    assert_eq!(modem.handle("AT+CFUN=1"), ["OK"]);
    modem.tick(later(2));
    assert!(modem.registered());
    assert!(pipe.text().contains("+CREG: 1,\"") && pipe.text().contains("+CSQ: "));
    let times = pipe.text().matches("%CTZV: ").count();
    assert_eq!(times, 2, "at the connection and with the registration");
}

#[test]
fn signal_data_context_and_generation() {
    let modem = modem();
    let signal = modem.handle("AT+CSQ")[0].replace("+CSQ: ", "");
    let values: Vec<i64> = signal.split(',').map(|v| v.parse().unwrap()).collect();
    assert!(values.len() == 22 && (44..=140).contains(&values[8]));
    assert_eq!(
        modem.handle("AT+CGDCONT=1,\"IP\",\"internet\",,0,0"),
        ["OK"]
    );
    assert_eq!(
        modem.handle("AT+CGCONTRDP=1")[0],
        "+CGCONTRDP: 1,5,\"internet\",10.0.2.15/24,10.0.2.2,10.0.2.3"
    );
    assert_eq!(modem.set_rat("3g").unwrap(), "umts");
    assert_eq!(modem.current_rat(), "umts");
    assert_eq!(
        modem.set_rat("6g").unwrap_err().kind,
        ErrorKind::InvalidParams
    );
    assert!(modem.set_signal(101.0).is_err());
}

#[test]
fn network_time_names_the_zone() {
    let line = modem().with(|state| state.network_time(utc(2026, 12, 3, 15, 21, 48)));
    assert_eq!(line, "%CTZV: 26/12/03:15:21:48+12:0:Europe!Moscow");
}

#[test]
fn the_sim_carries_iccid_mnc_length_and_number() {
    let mut subscriber = megafon();
    subscriber.number = "+79161234567".to_string();
    let mut sim = SimCard::new(&subscriber).unwrap();
    let answer = sim.io("AT+CRSM=176,12258,0,0,10");
    let swapped: Vec<char> = answer[0].rsplit(',').next().unwrap().chars().collect();
    let iccid: String = swapped.chunks(2).flat_map(|p| [p[1], p[0]]).collect();
    assert_eq!(iccid, subscriber.iccid);
    assert!(sim.io("AT+CRSM=176,28589,0,0,4")[0].ends_with("02"));
    assert_eq!(sim.io("AT+CRSM=176,1,0,0,4"), ["+CRSM: 106,130", "OK"]);
    let record = msisdn_record("+79161234567");
    assert_eq!(record.len(), 56);
    assert_eq!(&record[28..], "07919761214365F7FFFFFFFFFFFF");
    assert_eq!(msisdn_record(""), "FF".repeat(28));
    assert_eq!(&msisdn_record("5551234")[28..34], "058155");
    assert_eq!(
        sim.io("AT+CRSM=178,28480,1,4,28")[0],
        format!("+CRSM: 144,0,{record}")
    );
    let modem = build(subscriber, true);
    assert_eq!(
        modem.handle("AT+CNUM"),
        ["+CNUM: \"\",\"+79161234567\",145", "OK"]
    );
    assert_eq!(build(megafon(), true).handle("AT+CNUM"), ["OK"]);
}

#[test]
fn a_dialled_call_and_the_other_side() {
    let modem = modem();
    assert_eq!(modem.handle("ATD+79161234567;"), ["OK"]);
    assert_eq!(
        modem.handle("AT+CLCC"),
        ["+CLCC: 1,0,2,0,0,79161234567,145", "OK"]
    );
    assert!(modem.in_voice_call());
    modem.remote_call("accept", "79161234567").unwrap();
    assert_eq!(states(&modem), [(1, CallState::Active)]);
    modem.remote_call("hold", "+79161234567").unwrap();
    assert_eq!(states(&modem), [(1, CallState::Held)]);
    modem.remote_call("end", "+79161234567").unwrap();
    assert_eq!(modem.handle("AT+CLCC"), ["OK"]);
    let gone = modem.remote_call("accept", "+79161234567").unwrap_err();
    assert_eq!(gone.kind, ErrorKind::NotFound);
}

#[test]
fn incoming_waiting_and_swap() {
    let modem = modem();
    modem.remote_call("incoming", "+79001112233").unwrap();
    assert_eq!(states(&modem), [(1, CallState::Incoming)]);
    assert_eq!(modem.handle("ATA"), ["OK"]);
    modem.remote_call("incoming", "+79004445566").unwrap();
    assert_eq!(states(&modem)[1], (2, CallState::Waiting));
    modem.handle("AT+CHLD=2");
    assert_eq!(
        states(&modem),
        [(1, CallState::Held), (2, CallState::Active)]
    );
    modem.handle("AT+CHLD=1");
    assert_eq!(states(&modem), [(1, CallState::Active)]);
    modem.handle("AT+CHLD=11");
    assert!(states(&modem).is_empty());
}

#[test]
fn reject_busy_and_timers() {
    let modem = modem();
    modem.remote_call("incoming", "+79001112233").unwrap();
    let busy = modem.remote_call("incoming", "+79001112234").unwrap_err();
    assert_eq!(busy.kind, ErrorKind::Busy);
    assert_eq!(modem.handle("ATH"), ["OK"]);
    modem.handle("ATD89161234567;");
    assert_eq!(states(&modem), [(1, CallState::Dialing)]);
    modem.tick(later(3));
    assert_eq!(states(&modem), [(1, CallState::Alerting)]);
    modem.remote_call("reject", "89161234567").unwrap();
    assert!(states(&modem).is_empty());
    modem.with(|state| state.registration = 0);
    let off = modem.remote_call("incoming", "+79001112233").unwrap_err();
    assert_eq!(off.kind, ErrorKind::VmState);
}

#[test]
fn a_sent_sms_gets_a_reference() {
    let modem = modem();
    let mut pending = String::new();
    assert_eq!(modem.process(&mut pending, "AT+CMGS=23"), ["> "]);
    let line = format!("{SUBMIT}\x1a");
    assert_eq!(modem.process(&mut pending, &line), ["+CMGS: 1", "OK"]);
    assert!(pending.is_empty());
    assert_eq!(modem.process(&mut pending, "AT+CMGS=23"), ["> "]);
    assert_eq!(modem.process(&mut pending, "00\x1a"), ["+CMS ERROR: 304"]);
}

#[test]
fn incoming_sms_parts_wait_for_the_acknowledgement() {
    let modem = modem();
    let pipe = Pipe::default();
    modem.attach(1, Box::new(pipe.clone()));
    assert_eq!(
        modem.deliver_sms("+79001234567", &"x".repeat(200)).unwrap(),
        2
    );
    let parts = || pipe.text().matches("+CMT: ").count();
    modem.tick(Instant::now());
    modem.tick(later(1));
    assert_eq!(parts(), 1);
    assert_eq!(modem.handle("AT+CNMA=1"), ["OK"]);
    modem.tick(later(1));
    assert_eq!(parts(), 2);
    let text = pipe.text();
    let mut lines = text
        .split('\r')
        .skip_while(|line| !line.starts_with("+CMT: "));
    let header = lines.next().unwrap();
    let pdu = lines.next().unwrap();
    assert!(pdu.starts_with("0044"));
    assert_eq!(header, format!("+CMT: {}", (pdu.len() - 2) / 2));
}

#[test]
fn a_channel_is_served_to_its_end() {
    let modem = modem();
    let pipe = Pipe::default();
    modem.client(&b"AT+CPIN?\rAT+CFUN?\r"[..], Box::new(pipe.clone()));
    assert!(pipe.text().ends_with("+CPIN: READY\rOK\r+CFUN: 1\rOK\r"));
    // The channel ended, the next one gets the unsolicited lines again.
    assert!(modem.attach(2, Box::new(Pipe::default())).is_none());
}
