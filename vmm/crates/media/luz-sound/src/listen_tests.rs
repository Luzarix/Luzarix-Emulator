// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Programs that listen to a muted device.

use std::io::Write;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use luz_platform::pipe::{PipeStream, PipeWriter};
use luz_platform::shared::monotonic_us;

use super::tests::{Bench, WAIT, bench, until};
use super::*;
use crate::format::tests::header;

/// Plays periods of 10 ms with `value` in every sample, one each 10 ms.
fn play(writer: &mut PipeWriter, periods: usize, value: i16) {
    for _ in 0..periods {
        let mut packet = header(1, 2, 48_000, 1920).to_vec();
        packet.extend(value.to_le_bytes().repeat(960));
        writer.write_all(&packet).expect("the runtime reads");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn plays(bench: &Bench) -> PipeWriter {
    let crosvm = PipeStream::connect(&bench.pipe, WAIT).and_then(PipeStream::split);
    crosvm.expect("connects").1
}

#[test]
fn listeners_hear_a_muted_device_and_one_that_does_not_read_holds_up_nobody() {
    let bench = bench("listen");
    let endpoint = bench.sound.endpoint();
    let (mut hearing, hangup) = hear(endpoint, WAIT).expect("listens");
    let (asleep, asleep_hangup) = hear(endpoint, WAIT).expect("listens too");
    until("both are in", || bench.sound.listening() == 2);
    assert!(!bench.sound.heard(), "nothing plays yet");
    let (mut crosvm, before) = (plays(&bench), monotonic_us());
    let (told, blocks) = channel();
    let listens = std::thread::spawn(move || {
        while let Ok(block) = hearing.block() {
            told.send(block).expect("the test listens");
        }
    });
    let started = Instant::now();
    // More than the pipe and the queue of the sleeping one hold.
    play(&mut crosvm, 110, 1_234);
    assert!(started.elapsed() < WAIT, "the sound waited for a listener");
    assert!(bench.sound.heard(), "a listener hears a muted device");
    drop((asleep, asleep_hangup));
    until("the sleeping one is gone", || bench.sound.listening() == 1);
    // The other goes while nothing plays, and is seen to go.
    drop(hangup);
    until("nobody listens", || bench.sound.listening() == 0);
    assert!(!bench.sound.heard());
    listens.join().expect("ends");
    let blocks: Vec<Block> = blocks.iter().collect();
    assert!(blocks[0].time_us >= before);
    assert!(blocks.is_sorted_by(|a, b| a.time_us < b.time_us));
    // Periods that come too slowly are put right with silence, and a busy computer may lose some; the sleeping one lost more.
    let whole = |block: &&Block| block.samples == [1_234; 960];
    let heard = blocks.iter().filter(whole).count();
    assert!(heard > 60, "{heard} of 110");
}

#[test]
fn a_hangup_ends_a_listener_that_waits() {
    let bench = bench("hangup");
    let (mut hearing, hangup) = hear(bench.sound.endpoint(), WAIT).expect("listens");
    let waits = std::thread::spawn(move || hearing.block().is_err());
    drop(hangup);
    assert!(waits.join().expect("ends"));
    until("nobody listens", || bench.sound.listening() == 0);
}
