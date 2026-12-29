// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// What happens at the second `at` of a run: whether the device is watched, whether the agent answers, what ADB says.
type World = fn(at: u64) -> (bool, bool, Adb);

/// The seconds at which a freeze was told, sampling every 5 s for `until` seconds; `skip` adds to the clock after a
/// second (a host that slept, a loop that came late).
fn told(world: World, until: u64, skip: (u64, u64)) -> Vec<u64> {
    let mut freeze = Freeze::default();
    let mut found = Vec::new();
    for at in (0..=until).step_by(5) {
        let (watched, agent_answered, adb) = world(at);
        let shift = if at > skip.0 { skip.1 } else { 0 };
        let now = Duration::from_secs(at + shift);
        let asked = freeze.wants_adb(now, agent_answered);
        let sample = Sample {
            now,
            watched,
            agent_answered,
            adb: asked.then_some(adb),
            lowered: false,
        };
        if freeze.step(sample) {
            found.push(at);
        }
    }
    found
}

fn both_dead_after_100(at: u64) -> (bool, bool, Adb) {
    let dead = at > 100;
    (true, !dead, if dead { Adb::Silent } else { Adb::Answered })
}

#[test]
fn both_paths_dead_are_told_once_after_a_minute() {
    assert_eq!(told(both_dead_after_100, 400, (0, 0)), [160]);
}

#[test]
fn an_agent_alone_dead_is_no_frozen_device() {
    let adb_answers: World = |at| (true, at <= 100, Adb::Answered);
    assert!(told(adb_answers, 600, (0, 0)).is_empty());
    let adb_busy: World = |at| (true, at <= 100, Adb::Unknown);
    assert!(told(adb_busy, 600, (0, 0)).is_empty());
}

#[test]
fn an_agent_that_never_answered_says_nothing() {
    let world: World = |_| (true, false, Adb::Silent);
    assert!(told(world, 600, (0, 0)).is_empty());
}

#[test]
fn a_paused_device_is_not_frozen_and_counts_anew_afterwards() {
    let world: World = |at| (!(100..300).contains(&at), at <= 90, Adb::Silent);
    assert_eq!(told(world, 500, (0, 0)), [355]);
}

#[test]
fn a_host_that_slept_or_a_late_loop_starts_the_count_again() {
    // The host sleeps for an hour at second 140, or the loop comes 6 s late there.
    for lost in [3600, 6] {
        assert_eq!(told(both_dead_after_100, 400, (140, lost)), [205]);
    }
    // A loop that is late by less than 5 s goes on counting.
    assert_eq!(told(both_dead_after_100, 400, (140, 4)), [160]);
}

#[test]
fn an_answer_ends_the_freeze_and_a_later_one_is_told_again() {
    let world: World = |at| {
        let answers = at <= 20 || (200..210).contains(&at);
        (true, answers, Adb::Silent)
    };
    assert_eq!(told(world, 400, (0, 0)), [80, 265]);
}

#[test]
fn the_silence_of_a_device_with_a_lowered_share_counts_only_once_it_has_the_usual_one() {
    let mut freeze = Freeze::default();
    let mut lowered = true;
    let mut raised = Vec::new();
    let mut found = Vec::new();
    for at in (0..=400).step_by(5) {
        let now = Duration::from_secs(at);
        let agent_answered = at <= 100;
        let adb = freeze.wants_adb(now, agent_answered).then_some(Adb::Silent);
        let sample = Sample {
            now,
            watched: true,
            agent_answered,
            adb,
            lowered,
        };
        if freeze.step(sample) {
            found.push(at);
        }
        // The share follows the doubt, as the device runtime does it.
        if lowered == freeze.doubted() {
            lowered = !lowered;
            raised.push(at);
        }
    }
    // Asked from 130 on; up at once, so 30 s of silence count from there; down again when it is told.
    assert_eq!((found, raised), (vec![160], vec![130, 160]));
}
