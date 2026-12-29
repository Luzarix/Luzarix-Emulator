// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The board's touchscreen: contacts with pressure and size, taps and swipes with human timing.

use std::f64::consts::PI;
use std::thread;

use crate::input::{
    ABS_MT_PRESSURE, ABS_MT_SLOT, ABS_MT_TOUCH_MAJOR, ABS_MT_TOUCH_MINOR, ABS_MT_TRACKING_ID,
    ABS_MT_X, ABS_MT_Y, ABS_X, ABS_Y, BTN_TOUCH, EV_ABS, EV_KEY, EV_SYN, Event, InputDevice,
    PRESSURE_MAX, Sleep, sleep_seconds,
};
use crate::random::Random;

/// One finger on the screen: slot, tracking id (-1 lifts it), position in pixels, pressure 0-1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub slot: i32,
    pub tracking: i32,
    pub x: i32,
    pub y: i32,
    pub pressure: f64,
}

impl Contact {
    pub fn new(slot: i32, tracking: i32, x: i32, y: i32, pressure: f64) -> Contact {
        Contact {
            slot,
            tracking,
            x,
            y,
            pressure,
        }
    }

    /// A lifted finger.
    pub fn lift(slot: i32, x: i32, y: i32) -> Contact {
        Contact::new(slot, -1, x, y, 0.5)
    }
}

/// The board's touchscreen (crosvm patch 0004): every contact carries pressure and contact size.
///
/// Contact size follows a fingertip model at the screen density: about 6.5-9.5 mm long, a bit narrower,
/// growing with pressure. A contact never goes out with pressure 0 (Android would take a zero-pressure contact
/// on a pressure-capable screen for hovering).
pub struct Touchscreen {
    pub device: InputDevice,
    px_per_mm: f64,
    random: Random,
    sleep: Sleep,
}

impl Touchscreen {
    pub fn new(device: InputDevice, dpi: u32) -> Touchscreen {
        Touchscreen {
            device,
            px_per_mm: f64::from(dpi) / 25.4,
            random: Random::new(),
            sleep: Box::new(thread::sleep),
        }
    }

    /// Replaces the waits (tests).
    pub fn with_sleep(mut self, sleep: Sleep) -> Touchscreen {
        self.sleep = sleep;
        self
    }

    pub fn contact_events(&self, contact: &Contact) -> Vec<Event> {
        let mut events = vec![
            (EV_ABS, ABS_MT_SLOT, contact.slot),
            (EV_ABS, ABS_MT_TRACKING_ID, contact.tracking),
        ];
        if contact.tracking >= 0 {
            let pressure = contact.pressure.clamp(0.0, 1.0);
            let major = self.px_per_mm * (6.5 + 3.0 * pressure);
            events.extend([
                (EV_ABS, ABS_MT_X, contact.x),
                (EV_ABS, ABS_MT_Y, contact.y),
                (
                    EV_ABS,
                    ABS_MT_PRESSURE,
                    ((pressure * PRESSURE_MAX).round_ties_even() as i32).max(1),
                ),
                (EV_ABS, ABS_MT_TOUCH_MAJOR, major.round_ties_even() as i32),
                (
                    EV_ABS,
                    ABS_MT_TOUCH_MINOR,
                    (major * 0.82).round_ties_even() as i32,
                ),
            ]);
        }
        events
    }

    /// One frame of contacts, with the single-touch axes of the first finger down.
    pub fn frame(&self, contacts: &[Contact]) -> bool {
        let mut events: Vec<Event> = contacts
            .iter()
            .flat_map(|contact| self.contact_events(contact))
            .collect();
        let down: Vec<&Contact> = contacts
            .iter()
            .filter(|contact| contact.tracking >= 0)
            .collect();
        events.push((EV_KEY, BTN_TOUCH, i32::from(!down.is_empty())));
        if let Some(first) = down.first() {
            events.extend([(EV_ABS, ABS_X, first.x), (EV_ABS, ABS_Y, first.y)]);
        }
        events.push((EV_SYN, 0, 0));
        self.device.send(&events)
    }

    pub fn tap(&self, x: i32, y: i32) {
        let random = &self.random;
        let tracking = random.int(1, 65000);
        let (x, y) = (x + random.int(-2, 2), y + random.int(-2, 2));
        let peak = random.uniform(0.35, 0.6);
        let holds = random.int(2, 4);
        self.frame(&[Contact::new(0, tracking, x, y, peak * 0.6)]);
        for step in 0..holds {
            sleep_seconds(&self.sleep, random.uniform(0.015, 0.03));
            let pressure = peak
                * (1.0
                    - 0.25 * (f64::from(step) - f64::from(holds) / 2.0).abs() / f64::from(holds));
            let (jx, jy) = (x + random.int(-1, 1), y + random.int(-1, 1));
            self.frame(&[Contact::new(0, tracking, jx, jy, pressure)]);
        }
        sleep_seconds(&self.sleep, random.uniform(0.01, 0.03));
        self.frame(&[Contact::lift(0, x, y)]);
    }

    pub fn swipe(&self, from: (i32, i32), to: (i32, i32), duration_ms: u32) {
        let tracking = self.random.int(1, 65000);
        let steps = (duration_ms / 12).max(6);
        let peak = self.random.uniform(0.3, 0.55);
        let (dx, dy) = (f64::from(to.0 - from.0), f64::from(to.1 - from.1));
        for step in 0..=steps {
            let part = f64::from(step) / f64::from(steps);
            let eased = 0.5 - 0.5 * (PI * part).cos();
            let pressure = peak * (0.7 + 0.3 * (PI * part).sin());
            let x = (f64::from(from.0) + dx * eased) as i32;
            let y = (f64::from(from.1) + dy * eased) as i32;
            self.frame(&[Contact::new(0, tracking, x, y, pressure)]);
            sleep_seconds(
                &self.sleep,
                f64::from(duration_ms) / f64::from(steps) / 1000.0,
            );
        }
        self.frame(&[Contact::lift(0, to.0, to.1)]);
    }
}
