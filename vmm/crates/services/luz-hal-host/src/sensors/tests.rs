// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The sensor cases of `tests/runtime/test_motion.py`, and the wire form.

use std::io::{self, Cursor, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::readings::{FAR_CM, NEAR_CM, batch, message};
use super::*;
use crate::tests::Scratch;
use crate::wire::quiet;

fn service(model: &str, in_call: Option<InCallFn>) -> SensorsService {
    let service = SensorsService::open(None, None, in_call, local_time_at(0), quiet()).unwrap();
    service.set_model(model, Some(0.0)).unwrap();
    {
        let mut inner = service.lock();
        inner.model.cal.hand_pitch = 45.0;
        inner.model.cal.hand_roll = 0.0;
    }
    service
}

fn value(values: &readings::Values, name: &str) -> Option<Vec<f64>> {
    values
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, v)| v.clone())
}

#[test]
fn sensors_report_near_and_covered_light_in_a_call() {
    let calling = Arc::new(AtomicBool::new(false));
    let flag = calling.clone();
    let check: InCallFn = Arc::new(move || flag.load(Ordering::SeqCst));
    let s = service("hand", Some(check));
    assert_eq!(value(&s.readings(0, 1), "proximity"), Some(vec![FAR_CM]));
    calling.store(true, Ordering::SeqCst);
    let mut near_at = None;
    for tick in 1..400 {
        let values = s.readings(tick, 1);
        if value(&values, "proximity") == Some(vec![NEAR_CM]) {
            near_at = Some(tick);
            assert!(value(&values, "light").unwrap()[0] <= 3.0);
            break;
        }
    }
    assert!(near_at.is_some_and(|t| t < 200), "{near_at:?}");
}

#[test]
fn the_rate_follows_the_fastest_motion_sensor_android_asks() {
    let s = service("table", None);
    let on = |handle, period_ms| ActiveSensor {
        handle,
        period_ms,
        system: false,
    };
    assert_eq!(s.set_active(Some(&[on(0, 66.67)])), 6);
    assert_eq!(s.set_active(Some(&[on(0, 66.67), on(2, 10.0)])), 1);
    assert_eq!(s.set_active(Some(&[on(5, 200.0)])), 20);
    assert_eq!(s.set_active(Some(&[])), 20);
    assert_eq!(s.set_active(Some(&[on(0x0100_0001, 20.0)])), 2);
    assert_eq!(s.set_active(None), 1);
}

#[test]
fn a_device_at_rest_sends_at_2_hz_while_only_android_listens() {
    let s = service("table", None);
    let on = |handle, system| ActiveSensor {
        handle,
        period_ms: 66.67,
        system,
    };
    s.rest(true);
    assert_eq!(s.lock().pace.stride(), 1, "who listens is not known yet");
    assert_eq!(s.set_active(Some(&[on(0, true)])), 50);
    assert_eq!(s.set_active(Some(&[])), 50);
    assert_eq!(s.set_active(Some(&[on(0, false)])), 6, "an app listens");
    assert_eq!(s.set_active(Some(&[on(0, true), on(5, false)])), 6);
    assert_eq!(s.set_active(Some(&[on(0, true)])), 50);
    s.lock().pace.hurry = false;
    s.rest(false);
    let inner = s.lock();
    assert_eq!((inner.pace.stride(), inner.pace.hurry), (6, true));
}

#[test]
fn an_older_agent_does_not_say_who_listens() {
    let sensor: ActiveSensor = serde_json::from_str(r#"{"handle":0,"period_ms":66.67}"#).unwrap();
    assert!(!sensor.system);
}

#[test]
fn a_turned_model_is_told_without_waiting_for_the_next_message() {
    let s = service("table", None);
    s.listens();
    s.rest(true);
    s.set_active(Some(&[]));
    s.lock().pace.hurry = false;
    let (sender, sent) = mpsc::channel();
    struct Pipe(mpsc::Sender<std::time::Instant>);
    impl Write for Pipe {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0
                .send(std::time::Instant::now())
                .map_err(io::Error::other)?;
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let stream = s.clone();
    let streaming = std::thread::spawn(move || stream.serve_data(Pipe(sender)));
    let first = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    s.set("accelerometer", &[9.8, 0.0, 0.0]).unwrap();
    let next = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        next - first < Duration::from_millis(400),
        "{:?}",
        next - first
    );
    let after = sent.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        after - next > Duration::from_millis(400),
        "{:?}",
        after - next
    );
    drop(sent);
    s.set_model("table", None).unwrap();
    assert!(streaming.join().unwrap().is_err());
}

#[test]
fn slow_sensors_keep_their_schedule_at_any_stride() {
    let s = service("table", None);
    for (stride, pressures) in [(1, 50), (6, 50), (20, 50), (50, 20)] {
        let mut sent = [0; 3];
        for tick in (0..1000).step_by(stride as usize) {
            let values = s.readings(tick, stride);
            for (index, name) in ["pressure", "light", "proximity"].iter().enumerate() {
                sent[index] += usize::from(value(&values, name).is_some());
            }
        }
        assert_eq!(sent, [pressures, 20, 5], "stride {stride}");
    }
}

#[test]
fn pins_hold_until_the_model_changes_and_the_choice_is_kept() {
    let dir = Scratch::create("sensors");
    let s = SensorsService::open(Some(&dir.0), None, None, local_time_at(0), quiet()).unwrap();
    s.set("light", &[123.0]).unwrap();
    assert!(s.set("radar", &[1.0]).is_err());
    assert_eq!(value(&s.readings(1, 1), "light"), Some(vec![123.0]));
    assert_eq!(s.describe().pinned, ["light"]);
    let status = s.set_model("walk", Some(370.0)).unwrap();
    assert!(status.pinned.is_empty() && status.motion.heading_deg == 10.0);
    assert!(s.set_model("bike", None).is_err());
    let kept = SensorsService::open(Some(&dir.0), None, None, local_time_at(0), quiet()).unwrap();
    assert_eq!(kept.describe().motion.model, Model::Walk);
    let (a, b) = (kept.lock().model.cal.clone(), s.lock().model.cal.clone());
    assert!(a.seed == b.seed && (a.hand_pitch - b.hand_pitch).abs() < 1e-9);
    let json = serde_json::to_value(kept.describe()).unwrap();
    assert!(json["model"] == "walk" && json["pinned"].is_array() && json["rate_hz"].is_number());
}

#[test]
fn messages_carry_the_simulator_header_and_text_reports() {
    let values: readings::Values = vec![
        ("accelerometer", vec![0.0, 9.80665, -0.5]),
        ("light", vec![12.0]),
    ];
    let bytes = batch(&values);
    let first = b"acceleration:0.00000:9.80665:-0.50000\n";
    assert_eq!(&bytes[..4], &(2u32 | 1 << 31).to_le_bytes());
    assert_eq!(&bytes[4..8], &(first.len() as u32).to_le_bytes());
    assert_eq!(&bytes[8..8 + first.len()], first);
    assert!(bytes.ends_with(b"light:12.00000\n"));
}

#[test]
fn the_control_channel_lists_the_sensors() {
    let s = service("table", None);
    let mut request = message(b"list-sensors");
    request[..4].copy_from_slice(&1u32.to_le_bytes());
    let mut answer = Vec::new();
    s.serve_control(Cursor::new(request), &mut answer).unwrap();
    assert_eq!(&answer[8..], format!("{}\n", sensor_mask()).as_bytes());
    assert_eq!(sensor_mask(), 0x2_07F7);
}

/// A data channel that tells about every message.
struct Told(mpsc::Sender<usize>);

impl Write for Told {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0
            .send(bytes.len())
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn readings_flow_only_while_the_driver_listens_and_the_machine_runs() {
    let s = service("table", None);
    let (told, messages) = mpsc::channel();
    let stream = s.clone();
    let thread = std::thread::spawn(move || stream.serve_data(Told(told)));
    let order = |text: &[u8]| {
        s.serve_control(Cursor::new(message(text)), io::sink())
            .unwrap();
    };
    let flows = || {
        while messages.try_recv().is_ok() {}
        messages.recv_timeout(Duration::from_millis(300)).is_ok()
    };
    assert!(!flows(), "before the driver starts");
    order(b"list-sensors");
    assert!(!flows(), "the driver opens its channel only now");
    order(b"time:1");
    assert!(flows());
    s.hold();
    assert!(!flows(), "the machine stands still");
    assert_eq!(s.describe().rate_hz, 0.0);
    s.release();
    assert!(flows());
    order(b"list-sensors");
    assert!(!flows(), "a driver that starts again");
    s.go_on();
    assert!(flows(), "a loaded Android asks for nothing");
    drop(messages);
    assert!(thread.join().unwrap().is_err());
}
