// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The device's clock is the computer's (`time.set`), and Android is told so. Its time service keeps the answer of its
//! last NTP question together with the elapsed time of then; after the machine stood still (a saved state) it would put
//! that old time back as soon as a network appears. Told as the `external` source, which the overlay `time-from-host`
//! puts first, the computer's time wins. Without the overlay the message changes nothing.

use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::log;

/// Android's services come later than the agent.
const TRIES: u32 = 24;
const TRY_AGAIN: Duration = Duration::from_secs(5);

/// A moment on both clocks: it stays true for as long as the machine does not stand still.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Moment {
    elapsed_ms: i64,
    unix_ms: i64,
}

/// What is still to be told, and whether a thread is at it.
#[derive(Default)]
struct Telling {
    newest: Option<Moment>,
    running: bool,
}

static TELLING: Mutex<Telling> = Mutex::new(Telling { newest: None, running: false });

fn telling() -> MutexGuard<'static, Telling> {
    TELLING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn milliseconds(clock: libc::clockid_t) -> i64 {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: a plain system call that fills a timespec of ours.
    unsafe { libc::clock_gettime(clock, &mut now) };
    now.tv_sec * 1000 + now.tv_nsec / 1_000_000
}

/// The clock was just set: Android hears of it on a thread of its own, so that the host waits for nothing.
pub fn tell_android() {
    let moment = Moment { elapsed_ms: milliseconds(libc::CLOCK_BOOTTIME), unix_ms: milliseconds(libc::CLOCK_REALTIME) };
    let mut state = telling();
    state.newest = Some(moment);
    if !state.running {
        state.running = thread::Builder::new().name("clock".into()).spawn(|| tell(suggest, TRY_AGAIN)).is_ok();
    }
}

/// Tells the newest moment until none is left; an older one is not tried again once a newer one is there.
fn tell(suggest: impl Fn(Moment) -> Result<(), String>, pause: Duration) {
    loop {
        let moment = {
            let mut state = telling();
            let Some(moment) = state.newest.take() else {
                state.running = false;
                return;
            };
            moment
        };
        for left in (0..TRIES).rev() {
            let Err(error) = suggest(moment) else {
                break;
            };
            if left == 0 {
                log(&format!("Android was not told the time: {error}"));
                break;
            }
            thread::sleep(pause);
            if telling().newest.is_some() {
                break;
            }
        }
    }
}

fn arguments(moment: Moment) -> [String; 6] {
    let (elapsed, unix) = (moment.elapsed_ms.to_string(), moment.unix_ms.to_string());
    ["time_detector".into(), "suggest_external_time".into(), "--elapsed_realtime".into(), elapsed, "--unix_epoch_time".into(), unix]
}

fn suggest(moment: Moment) -> Result<(), String> {
    let output = Command::new("/system/bin/cmd").args(arguments(moment)).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let said = if output.stderr.is_empty() { &output.stdout } else { &output.stderr };
    Err(String::from_utf8_lossy(said).lines().next().unwrap_or("no reason given").to_owned())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn the_newest_moment_is_told_and_a_refusal_is_tried_again() {
        let at = |elapsed_ms| Moment { elapsed_ms, unix_ms: 1_798_118_266_271 + elapsed_ms };
        *telling() = Telling { newest: Some(at(1)), running: true };
        let told = RefCell::new(Vec::new());
        let suggest = |moment: Moment| {
            told.borrow_mut().push(moment.elapsed_ms);
            match told.borrow().len() {
                1 => Err("no service yet".to_owned()),
                // The clock is set again while this one is being told, and while the next one is refused.
                2 | 3 => {
                    telling().newest = Some(at(told.borrow().len() as i64));
                    if told.borrow().len() == 3 { Err("busy".to_owned()) } else { Ok(()) }
                }
                _ => Ok(()),
            }
        };
        tell(suggest, Duration::ZERO);
        assert_eq!(*told.borrow(), [1, 1, 2, 3]);
        assert!(!telling().running);
        assert_eq!(arguments(at(7))[2..], ["--elapsed_realtime", "7", "--unix_epoch_time", "1798118266278"]);
    }
}
