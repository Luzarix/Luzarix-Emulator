// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the touchscreen and keyboard events.

use std::sync::{Arc, Mutex};

use super::*;

#[derive(Clone, Default)]
pub(crate) struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Capture {
    pub(crate) fn events(&self) -> Vec<Event> {
        self.0
            .lock()
            .unwrap()
            .chunks(8)
            .map(|e| {
                let kind = u16::from_le_bytes([e[0], e[1]]);
                let code = u16::from_le_bytes([e[2], e[3]]);
                (kind, code, i32::from_le_bytes([e[4], e[5], e[6], e[7]]))
            })
            .collect()
    }
}

fn no_wait() -> Sleep {
    Box::new(|_| {})
}

#[test]
fn events_are_little_endian_triples() {
    assert_eq!(
        encode(&[(3, 0x39, -1)]),
        [3, 0, 0x39, 0, 0xff, 0xff, 0xff, 0xff]
    );
}

#[test]
fn a_contact_carries_pressure_and_size() {
    let capture = Capture::default();
    let touch = Touchscreen::new(InputDevice::with_sink(Box::new(capture.clone())), 320)
        .with_sleep(no_wait());
    assert!(touch.frame(&[Contact::new(0, 7, 100, 200, 0.5)]));
    // 320 dpi: 12.6 px/mm; major 8 mm → 100.79 px, minor 82 %.
    assert_eq!(
        capture.events(),
        [
            (EV_ABS, ABS_MT_SLOT, 0),
            (EV_ABS, ABS_MT_TRACKING_ID, 7),
            (EV_ABS, ABS_MT_X, 100),
            (EV_ABS, ABS_MT_Y, 200),
            (EV_ABS, ABS_MT_PRESSURE, 128),
            (EV_ABS, ABS_MT_TOUCH_MAJOR, 101),
            (EV_ABS, ABS_MT_TOUCH_MINOR, 83),
            (EV_KEY, BTN_TOUCH, 1),
            (EV_ABS, ABS_X, 100),
            (EV_ABS, ABS_Y, 200),
            (EV_SYN, 0, 0),
        ]
    );
    let lifted = touch.contact_events(&Contact::lift(0, 1, 2));
    assert_eq!(
        lifted,
        [(EV_ABS, ABS_MT_SLOT, 0), (EV_ABS, ABS_MT_TRACKING_ID, -1)]
    );
    let light = touch.contact_events(&Contact::new(0, 1, 0, 0, 0.0));
    assert_eq!(light[4], (EV_ABS, ABS_MT_PRESSURE, 1)); // never 0: that is hovering
    assert_eq!(touch.device.sent(), 1);
}

#[test]
fn a_tap_presses_holds_and_lifts() {
    let capture = Capture::default();
    let touch = Touchscreen::new(InputDevice::with_sink(Box::new(capture.clone())), 320)
        .with_sleep(no_wait());
    touch.tap(300, 400);
    let events = capture.events();
    let ids: Vec<i32> = events
        .iter()
        .filter(|e| e.1 == ABS_MT_TRACKING_ID)
        .map(|e| e.2)
        .collect();
    assert!((4..=6).contains(&ids.len()));
    assert!(
        ids[..ids.len() - 1]
            .iter()
            .all(|&id| id == ids[0] && id >= 1)
    );
    assert_eq!(*ids.last().unwrap(), -1);
    let touches: Vec<i32> = events
        .iter()
        .filter(|e| e.1 == BTN_TOUCH)
        .map(|e| e.2)
        .collect();
    assert_eq!(touches.last(), Some(&0));
    assert!(
        events
            .iter()
            .filter(|e| e.1 == ABS_MT_X)
            .all(|e| (297..=303).contains(&e.2))
    );
}

#[test]
fn a_swipe_eases_from_start_to_end() {
    let capture = Capture::default();
    let touch = Touchscreen::new(InputDevice::with_sink(Box::new(capture.clone())), 320)
        .with_sleep(no_wait());
    touch.swipe((100, 1000), (100, 200), 120);
    let ys: Vec<i32> = capture
        .events()
        .iter()
        .filter(|e| e.1 == ABS_MT_Y)
        .map(|e| e.2)
        .collect();
    assert_eq!(ys.len(), 11); // 120 ms / 12 = 10 steps, both ends
    assert_eq!((ys[0], ys[10]), (1000, 200));
    assert!(ys.windows(2).all(|pair| pair[1] <= pair[0]));
}

#[test]
fn keys_hold_shift_for_shifted_characters() {
    let capture = Capture::default();
    let keyboard =
        Keyboard::new(InputDevice::with_sink(Box::new(capture.clone()))).with_sleep(no_wait());
    keyboard.type_text("aB!");
    let keys: Vec<(u16, i32)> = capture
        .events()
        .iter()
        .filter(|e| e.0 == EV_KEY)
        .map(|e| (e.1, e.2))
        .collect();
    assert_eq!(
        keys,
        [
            (30, 1),
            (30, 0),
            (42, 1),
            (48, 1),
            (48, 0),
            (42, 0),
            (42, 1),
            (2, 1),
            (2, 0),
            (42, 0)
        ]
    );
}

#[test]
fn a_device_before_crosvm_connects_counts_failures() {
    let device = InputDevice::of(Arc::new(Mutex::new(None)));
    assert!(!device.send(&[(EV_SYN, 0, 0)]));
    assert_eq!((device.sent(), device.failed()), (0, 1));
}
