// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! When the guest's clock is set, and when it is only looked at.

use std::sync::Mutex;

use super::*;

struct Guest {
    offset_ms: i64,
    calls: Mutex<Vec<(String, Value)>>,
}

impl Agent for Guest {
    fn call(&self, method: &str, params: Value, _timeout: Duration) -> Result<Value, AgentError> {
        self.calls
            .lock()
            .unwrap()
            .push((method.to_string(), params));
        match method {
            "time.get" => Ok(json!({"unix_ms": 1_000_000_000 + self.offset_ms})),
            "time.set" => Ok(json!({})),
            _ => Err(AgentError::new(AgentErrorKind::NotSupported, "no")),
        }
    }
}

fn keeper(offset_ms: i64) -> (TimeKeeper, Arc<Guest>, Arc<Mutex<Vec<String>>>) {
    let guest = Arc::new(Guest {
        offset_ms,
        calls: Mutex::new(Vec::new()),
    });
    let notes = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&notes);
    let agent: Arc<dyn Agent> = guest.clone();
    let keeper = TimeKeeper::with(
        agent,
        Arc::new(move |line: &str| log.lock().unwrap().push(line.to_string())),
        INTERVAL,
        THRESHOLD_MS,
        Box::new(|| 1_000_000.0),
    );
    (keeper, guest, notes)
}

#[test]
fn a_small_offset_is_left_alone() {
    let (keeper, guest, notes) = keeper(50);
    assert_eq!(keeper.sync(), Ok(None));
    assert_eq!(guest.calls.lock().unwrap().len(), 1);
    assert!(notes.lock().unwrap().is_empty());
}

#[test]
fn the_first_look_tells_android_the_time_though_the_clock_is_right() {
    let (keeper, guest, notes) = keeper(20);
    assert_eq!(keeper.sync_as(true), Ok(None));
    let methods = |guest: &Guest| -> Vec<String> {
        let calls = guest.calls.lock().unwrap();
        calls.iter().map(|(method, _)| method.clone()).collect()
    };
    assert_eq!(methods(&guest), ["time.get", "time.set"]);
    assert_eq!(keeper.sync(), Ok(None));
    assert_eq!(methods(&guest), ["time.get", "time.set", "time.get"]);
    assert!(notes.lock().unwrap().is_empty());
}

#[test]
fn a_large_offset_sets_the_guest_clock() {
    let (keeper, guest, notes) = keeper(-1500);
    assert_eq!(keeper.sync(), Ok(Some(-1500)));
    let calls = guest.calls.lock().unwrap();
    assert_eq!(
        calls[1],
        ("time.set".to_string(), json!({"unix_ms": 1_000_000_000}))
    );
    assert_eq!(*notes.lock().unwrap(), ["guest clock corrected by 1500 ms"]);
}

/// Its clock stands 40 s behind; Android puts that time back at the third question.
struct PutsItBack(Mutex<(i64, Vec<String>)>);

impl Agent for PutsItBack {
    fn call(&self, method: &str, _: Value, _: Duration) -> Result<Value, AgentError> {
        let mut state = self.0.lock().unwrap();
        state.1.push(method.to_string());
        if method == "time.set" {
            state.0 = 0;
        } else if state.1.iter().filter(|call| *call == "time.get").count() == 3 {
            state.0 = -40_000;
        }
        Ok(json!({"unix_ms": 1_000_000_000 + state.0}))
    }
}

#[test]
fn a_clock_that_is_put_back_is_corrected_again_soon() {
    let guest = Arc::new(PutsItBack(Mutex::new((-40_000, Vec::new()))));
    let agent: Arc<dyn Agent> = guest.clone();
    let clock: WallClock = Box::new(|| 1_000_000.0);
    let mut keeper = TimeKeeper::with(agent, Arc::new(|_| {}), INTERVAL, THRESHOLD_MS, clock);
    const AT_ONCE: &[Duration] = &[Duration::from_millis(1); 5];
    keeper.soon = AT_ONCE;
    let stop = Signal::new();
    std::thread::scope(|scope| {
        scope.spawn(|| keeper.run(&stop));
        // Set, looked at, put back and set; then five more looks and the long wait.
        while guest.0.lock().unwrap().1.len() < 10 {
            std::thread::yield_now();
        }
        stop.set();
    });
    let calls = guest.0.lock().unwrap().1.clone();
    let sets: Vec<usize> = (0..calls.len())
        .filter(|at| calls[*at] == "time.set")
        .collect();
    assert_eq!(sets, [1, 4]);
    assert_eq!(calls.len(), 10);
}

#[test]
fn the_loop_stops_and_logs_errors() {
    struct Gone;
    impl Agent for Gone {
        fn call(&self, method: &str, _: Value, _: Duration) -> Result<Value, AgentError> {
            Err(AgentError::unavailable(format!(
                "{method}: the agent session ended"
            )))
        }
    }
    let notes = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&notes);
    let stop = Signal::new();
    let keeper = TimeKeeper::with(
        Arc::new(Gone),
        Arc::new(move |line: &str| {
            log.lock().unwrap().push(line.to_string());
        }),
        Duration::from_millis(1),
        THRESHOLD_MS,
        Box::new(system_seconds),
    );
    std::thread::scope(|scope| {
        scope.spawn(|| keeper.run(&stop));
        while notes.lock().unwrap().is_empty() {
            std::thread::yield_now();
        }
        stop.set();
    });
    assert_eq!(
        notes.lock().unwrap()[0],
        "time sync: time.get: the agent session ended"
    );
}
