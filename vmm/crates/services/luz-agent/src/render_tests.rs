// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The cases of `tests/runtime/test_render_rate.py`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use PowerMode::{Balanced, Eco, Performance};

struct Rig {
    control: RenderRate,
    clock: Arc<Mutex<f64>>,
    applied: Arc<Mutex<Vec<u32>>>,
    seen: Arc<Mutex<HashSet<u32>>>,
}

impl Rig {
    fn tick(&self, seconds: f64) {
        *self.clock.lock().unwrap() += seconds;
    }

    fn last(&self) -> u32 {
        *self.applied.lock().unwrap().last().unwrap()
    }

    fn see(&self, pids: &[u32]) {
        *self.seen.lock().unwrap() = pids.iter().copied().collect();
    }

    fn step(&self) -> Option<PowerMode> {
        self.control.step().unwrap()
    }
}

fn rate(floor: PowerMode, pids: &[u32]) -> Rig {
    let clock = Arc::new(Mutex::new(1000.0));
    let applied = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::new(Mutex::new(pids.iter().copied().collect::<HashSet<u32>>()));
    let (now, applies, watchers) = (Arc::clone(&clock), Arc::clone(&applied), Arc::clone(&seen));
    let control = RenderRate::with_clock(
        Box::new(move || watchers.lock().unwrap().clone()),
        floor,
        Box::new(move |hz| {
            applies.lock().unwrap().push(hz);
            Ok(())
        }),
        Arc::new(|_| {}),
        DisplayRates::of(60),
        Box::new(move || *now.lock().unwrap()),
    );
    Rig {
        control,
        clock,
        applied,
        seen,
    }
}

#[test]
fn rates_are_divisors_of_the_display_rate_not_below_20_hz() {
    let rates = |hz| [Performance, Balanced, Eco].map(|mode| render_hz(mode, hz));
    assert_eq!(rates(60), [60, 30, 20]);
    assert_eq!(rates(120), [120, 60, 40]);
    assert_eq!(rates(90), [90, 45, 30]);
    assert_eq!(rates(30), [30, 30, 30]);
    assert_eq!(render_hz(Balanced, 45), 22); // Python's round: half to even
}

#[test]
fn thirty_caps_a_display_of_sixty() {
    let rates = |hz| {
        let rates = DisplayRates::of(hz);
        let rendered = [Performance, Balanced, Eco].map(|mode| rates.render_hz(mode));
        (rates.display_hz, rendered)
    };
    assert_eq!(rates(30), (60, [30, 30, 20]));
    assert_eq!(rates(60), (60, [60, 30, 20]));
    assert_eq!(rates(120), (120, [120, 60, 40]));
}

#[test]
fn an_idle_device_drops_to_its_floor_at_the_first_poll() {
    for (floor, hz) in [(Eco, 20), (Balanced, 30), (Performance, 0)] {
        let rig = rate(floor, &[]);
        assert_eq!(rig.step(), Some(floor));
        assert_eq!(*rig.applied.lock().unwrap(), [hz]); // 0: no cap
    }
}

#[test]
fn a_viewer_is_a_consumer_seen_in_two_polls_and_raises_at_once() {
    let rig = rate(Eco, &[]);
    rig.step();
    rig.see(&[4242]);
    assert_eq!(rig.step(), None); // one poll: maybe a screenshot
    assert!(!rig.control.watched());
    rig.tick(0.5);
    assert_eq!(rig.step(), Some(Performance));
    assert_eq!(rig.last(), 0);
    assert!(rig.control.watched());
}

#[test]
fn a_lower_mode_waits_10_s() {
    let rig = rate(Eco, &[7]);
    rig.step();
    rig.step();
    assert_eq!(rig.control.mode(), Some(Performance));
    rig.see(&[]);
    for _ in 0..20 {
        // the first poll without a viewer + 9.5 s
        rig.tick(0.5);
        assert_eq!(rig.step(), None);
    }
    rig.tick(0.5);
    assert_eq!(rig.step(), Some(Eco));
    assert_eq!(rig.last(), 20);
}

#[test]
fn a_driving_client_keeps_balanced_for_30_s() {
    let rig = rate(Eco, &[]);
    rig.step();
    rig.control.drive();
    assert_eq!(rig.step(), Some(Balanced));
    assert_eq!(rig.last(), 30);
    rig.tick(DRIVEN_S - 1.0);
    assert_eq!(rig.step(), None);
    assert_eq!(rig.control.mode(), Some(Balanced));
    rig.tick(1.0);
    assert_eq!(rig.step(), None); // no longer driven: eco in 10 s
    rig.tick(DOWN_AFTER_S);
    assert_eq!(rig.step(), Some(Eco));
}

#[test]
fn a_call_drives_until_30_s_after_its_end() {
    let rig = rate(Eco, &[]);
    let control = Arc::new(rig.control);
    control.step().unwrap();
    assert!(!control.driven());
    let call = control.call();
    assert_eq!(control.step(), Ok(Some(Balanced)));
    *rig.clock.lock().unwrap() += 600.0;
    assert!(control.driven(), "a long call");
    drop(call);
    *rig.clock.lock().unwrap() += DRIVEN_S - 1.0;
    assert!(control.driven());
    *rig.clock.lock().unwrap() += 1.0;
    assert!(!control.driven());
}

#[test]
fn the_floor_holds_and_a_pin_wins() {
    let rig = rate(Balanced, &[]);
    rig.step();
    rig.tick(60.0);
    assert_eq!(rig.step(), None); // never below the floor
    assert_eq!(rig.control.mode(), Some(Balanced));
    assert_eq!(rig.control.lowest(), Balanced);
    let status = rig.control.pin(Some(Eco));
    assert!(status.pinned);
    assert_eq!((status.mode, status.render_hz), (Eco, 20)); // the answer already names it
    assert_eq!(rig.control.lowest(), Eco);
    assert_eq!(rig.step(), Some(Eco)); // a pin applies at once
    assert_eq!(rig.last(), 20);
    rig.control.pin(None);
    assert_eq!(rig.step(), Some(Balanced));
    assert_eq!(
        PowerMode::from_name("turbo"),
        Err(UnknownMode("turbo".to_string()))
    );
}

#[test]
fn status_before_the_first_poll_is_the_full_rate() {
    let rig = rate(Eco, &[]);
    let status = serde_json::to_value(rig.control.status()).unwrap();
    assert_eq!(
        status,
        json!({"mode": "performance", "pinned": false, "watched": false, "floor": "eco", "render_hz": 60})
    );
}

#[test]
fn a_failed_apply_is_tried_again() {
    let tries = Arc::new(Mutex::new(0));
    let counted = Arc::clone(&tries);
    let control = RenderRate::new(
        Box::new(HashSet::new),
        Eco,
        Box::new(move |_| {
            *counted.lock().unwrap() += 1;
            Err(AgentError::unavailable("gone"))
        }),
        Arc::new(|_| {}),
        DisplayRates::of(60),
    );
    assert!(control.step().is_err());
    assert!(control.step().is_err());
    assert_eq!((*tries.lock().unwrap(), control.mode()), (2, None));
    assert_eq!(setting_params(20)["value"], "20");
}

#[test]
fn a_slow_apply_does_not_hold_up_clients() {
    let (entered, in_apply) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let released = Mutex::new(released);
    let control = RenderRate::new(
        Box::new(HashSet::new),
        Eco,
        Box::new(move |_| {
            entered.send(()).unwrap();
            // Bounded, so that a regression fails the assertion below instead of hanging.
            let limit = Duration::from_secs(5);
            let answer = released.lock().unwrap().recv_timeout(limit);
            answer.map_err(|_| AgentError::unavailable("held up"))
        }),
        Arc::new(|_| {}),
        DisplayRates::of(60),
    );
    std::thread::scope(|scope| {
        let poll = scope.spawn(|| control.step());
        in_apply.recv().unwrap();
        control.drive();
        assert_eq!((control.status().render_hz, control.mode()), (60, None));
        release.send(()).unwrap();
        assert_eq!(poll.join().unwrap(), Ok(Some(Eco)));
    });
}

#[test]
fn an_unknown_mode_reads_as_it_did() {
    let error = PowerMode::from_name("turbo").unwrap_err();
    assert_eq!(error.to_string(), "unknown power mode 'turbo'");
}
