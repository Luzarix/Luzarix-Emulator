// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Real processes of this test: `cmd` that starts a second program and waits for it.

use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};

use windows_sys::Win32::System::Threading::{GetProcessInformation, NORMAL_PRIORITY_CLASS};

use super::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `cmd` with a child: `ping` prints its first line once it runs.
struct Tree(Child);

impl Tree {
    fn start() -> Tree {
        let mut child = Command::new("cmd")
            .args(["/c", "ping -n 60 127.0.0.1"])
            // Its own class: tests started at a low priority would hand theirs down.
            .creation_flags(CREATE_NO_WINDOW | NORMAL_PRIORITY_CLASS)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.is_ok_and(|text| text.contains("127.0.0.1"))));
        Tree(child)
    }

    fn members(&self) -> [u32; 2] {
        let children = crate::processes::children_by_parent().unwrap();
        let started = &children[&self.0.id()];
        let ping = started.iter().copied().find(|pid| class(*pid).is_some());
        [self.0.id(), ping.unwrap()]
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let mut end = Command::new("taskkill");
        end.args(["/T", "/F", "/PID", &self.0.id().to_string()]);
        end.stdout(Stdio::null()).stderr(Stdio::null());
        let _ = end.creation_flags(CREATE_NO_WINDOW).status();
        let _ = self.0.wait();
    }
}

fn class(pid: u32) -> Option<u32> {
    Held::open(pid).unwrap().map(|held| held.usual_class)
}

fn economical(pid: u32) -> bool {
    let held = Held::open(pid).unwrap().unwrap();
    let mut state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ..Default::default()
    };
    let size = size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32;
    let into = (&raw mut state).cast();
    // SAFETY: the handle is open with query access; `state` is writable and of this size.
    let done =
        unsafe { GetProcessInformation(held.process.handle(), ProcessPowerThrottling, into, size) };
    checked(done).unwrap();
    state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0
}

#[test]
fn a_share_reaches_what_the_process_started_and_goes_back() {
    let tree = Tree::start();
    let shares = HostShares::default();
    let expect = |priority: u32, economy: bool| {
        for pid in tree.members() {
            assert_eq!((class(pid), economical(pid)), (Some(priority), economy));
        }
    };
    expect(NORMAL_PRIORITY_CLASS, false);
    let give = |share| shares.give(&[tree.0.id()], share).unwrap();
    give(ProcessorShare::Reduced);
    expect(BELOW_NORMAL_PRIORITY_CLASS, false);
    give(ProcessorShare::Economy);
    expect(BELOW_NORMAL_PRIORITY_CLASS, true);
    give(ProcessorShare::Usual);
    expect(NORMAL_PRIORITY_CLASS, false);
}

#[test]
fn a_process_that_ended_is_no_error() {
    let mut child = Command::new("cmd")
        .args(["/c", "exit"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap();
    child.wait().unwrap();
    // `child` holds the process open: its id still names the ended one.
    let given = HostShares::default().give(&[child.id()], ProcessorShare::Economy);
    given.unwrap();
}
