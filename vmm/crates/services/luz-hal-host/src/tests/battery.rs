// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The service cases of `tests/runtime/test_battery.py`.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use super::Scratch;
use crate::battery::{BatteryService, BatteryUpdate, ScreenFn};
use crate::wire::{Log, quiet};

#[test]
fn service_keeps_the_battery_and_checks_requests() {
    let dir = Scratch::create("battery");
    let service = BatteryService::open(&dir.0, quiet()).unwrap();
    let first = service.describe();
    assert!((55..=95).contains(&first.level) && first.plugged == "none");
    let update = BatteryUpdate {
        level: Some(33.0),
        plugged: Some("ac".into()),
        auto: Some(false),
        ..BatteryUpdate::default()
    };
    assert_eq!(service.set(&update).unwrap().status, "charging");
    let again = BatteryService::open(&dir.0, quiet()).unwrap().describe();
    assert!(again.design_mah == first.design_mah && again.plugged == "ac");
    let bad = [
        BatteryUpdate {
            plugged: Some("usb-c".into()),
            ..BatteryUpdate::default()
        },
        BatteryUpdate {
            usage: Some("gaming".into()),
            ..BatteryUpdate::default()
        },
        BatteryUpdate {
            level: Some(120.0),
            ..BatteryUpdate::default()
        },
        BatteryUpdate {
            temperature: Some(90.0),
            ..BatteryUpdate::default()
        },
    ];
    for update in bad {
        assert_eq!(
            service.set(&update).unwrap_err().kind.as_str(),
            "invalid_params"
        );
    }
}

#[test]
fn screen_watcher_keeps_the_last_known_state() {
    let dir = Scratch::create("battery-screen");
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = seen.clone();
    let log: Log = Arc::new(move |line| sink.lock().unwrap().push(line.to_string()));
    let service = BatteryService::open(&dir.0, log).unwrap();
    let answers = Arc::new(Mutex::new(vec![
        Ok(Some(true)),
        Err("agent down".to_string()),
        Ok(Some(false)),
        Ok(None),
    ]));
    let screen: ScreenFn =
        Arc::new(move || answers.lock().unwrap().pop().unwrap_or(Ok(Some(true))));
    let mut failed = false;
    for _ in 0..4 {
        service.watch_screen_once(&screen, &mut failed);
    }
    let lines = seen.lock().unwrap().clone();
    assert_eq!(
        lines,
        [
            "battery: screen off",
            "battery: screen state unknown (agent down)",
            "battery: screen on"
        ]
    );
}

/// A writer that fails after `left` writes (the board went away).
struct Board {
    lines: Arc<Mutex<Vec<String>>>,
    left: usize,
}

impl Write for Board {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Err(io::Error::from(io::ErrorKind::BrokenPipe));
        }
        self.left -= 1;
        self.lines
            .lock()
            .unwrap()
            .push(String::from_utf8_lossy(buf).into_owned());
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_board_gets_a_line_on_every_change() {
    let dir = Scratch::create("battery-feed");
    let service = BatteryService::open(&dir.0, quiet()).unwrap();
    let lines = Arc::new(Mutex::new(Vec::new()));
    let board = Board {
        lines: lines.clone(),
        left: 2,
    };
    let feeder = service.clone();
    let thread = std::thread::spawn(move || feeder.feed(board));
    while lines.lock().unwrap().is_empty() {
        std::thread::yield_now();
    }
    let update = BatteryUpdate {
        level: Some(77.0),
        auto: Some(false),
        ..BatteryUpdate::default()
    };
    while !thread.is_finished() {
        service.set(&update).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(thread.join().unwrap().is_err());
    let lines = lines.lock().unwrap();
    assert!(lines[0].starts_with("ac=0 status=2 ") && lines[0].ends_with('\n'));
    assert!(lines[1].contains(" capacity=77 "));
}
