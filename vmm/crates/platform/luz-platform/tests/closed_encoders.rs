// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A service that sends streams for weeks opens and closes many encoders: none may leave system objects behind. A file of
//! its own, because the count is of the whole process.
#![cfg(windows)]

use std::thread;
use std::time::{Duration, Instant};

use luz_platform::dxgi::preferred_luid;
use luz_platform::media::Codec;
use luz_platform::media::encoders::find;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

/// A closed encoder is released two seconds later (`media::mft`); the threads that do it wait long for a processor that
/// is full. The wait ends as soon as the count is back.
const RELEASED_WITHIN: Duration = Duration::from_secs(60);
/// What the system itself opens now and then: threads of its pools, their events.
const TOLERANCE: u32 = 40;

fn handles() -> u32 {
    let mut count = 0;
    // SAFETY: the pseudo handle of this process and a local that outlives the call.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.expect("counts");
    count
}

/// The count once it is not above `most`, or after the wait.
fn settled(most: u32) -> u32 {
    let end = Instant::now() + RELEASED_WITHIN;
    while handles() > most && Instant::now() < end {
        thread::sleep(Duration::from_millis(100));
    }
    handles()
}

#[test]
fn closed_encoders_leave_no_handles() {
    let Some(card) = preferred_luid() else {
        return;
    };
    let open_and_close = |times: usize| {
        for _ in 0..times {
            if let Err(reason) = find(Some(card), Codec::H264) {
                println!("{reason}");
            }
        }
    };
    // The first ones load the driver and start its threads.
    open_and_close(3);
    thread::sleep(Duration::from_secs(4));
    let before = handles();
    open_and_close(12);
    let (at_once, after) = (handles(), settled(before + TOLERANCE));
    println!("before {before}, at once {at_once}, settled {after}");
    assert!(after <= before + TOLERANCE, "{before} -> {after}");
}
