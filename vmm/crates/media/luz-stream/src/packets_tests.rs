// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Packets read back with the decoder of the same library, which is checked against libopus by its authors.

use std::f32::consts::TAU;

use opus_pure::OpusDecoder;

use super::*;

const TONE: f32 = 1_000.0;

/// The block of a tone that started at 0, at `time_us`.
fn tone(time_us: u64) -> Block {
    let first = frames(time_us);
    let sample = |n: usize| (f32::sin(TAU * TONE * n as f32 / RATE as f32) * 10_000.0) as i16;
    Block {
        time_us,
        samples: (first..first + 480).flat_map(|n| [sample(n); 2]).collect(),
    }
}

fn times(packets: &[Packet]) -> Vec<u64> {
    packets
        .iter()
        .map(|packet| packet.time_us / 1_000)
        .collect()
}

/// How much of `samples` (left and right in turn) is the tone, 0 to 1.
fn share_of_tone(samples: &[f32]) -> f32 {
    let (mut sin, mut cos, mut all) = (0.0, 0.0, 0.0);
    for (n, frame) in samples.as_chunks::<2>().0.iter().enumerate() {
        let (s, c) = f32::sin_cos(TAU * TONE * n as f32 / RATE as f32);
        sin += frame[0] * s;
        cos += frame[0] * c;
        all += frame[0] * frame[0];
    }
    2.0 * (sin * sin + cos * cos) / (all * (samples.len() / 2) as f32)
}

#[test]
fn the_tone_that_goes_in_comes_out() {
    let mut packets = Packets::new().unwrap();
    let sent: Vec<Packet> = (0..100)
        .flat_map(|n| packets.push(&tone(n * 10_000)).unwrap())
        .collect();
    assert_eq!(sent.len(), 50);
    assert!(sent[0].starts && sent[1..].iter().all(|packet| !packet.starts));
    let (mut decoder, mut heard) = (OpusDecoder::new(48_000, 2).unwrap(), Vec::new());
    for (n, packet) in sent.iter().enumerate() {
        assert_eq!(packet.time_us, n as u64 * 20_000);
        let mut part = vec![0.0; FRAMES * CHANNELS];
        let decoded = decoder.decode(&packet.data, FRAMES, &mut part);
        assert_eq!(decoded.unwrap(), FRAMES);
        heard.extend(part);
    }
    // Without the beginning, where the encoder has only just started.
    assert!(share_of_tone(&heard[9_600..]) > 0.99);
    let bytes: usize = sent.iter().map(|packet| packet.data.len()).sum();
    assert!(
        (8_000..=14_000).contains(&bytes),
        "96 kbit in a second: {bytes}"
    );
}

#[test]
fn a_short_hole_is_silence_and_what_comes_too_late_is_left_out() {
    let mut packets = Packets::new().unwrap();
    assert!(packets.push(&tone(0)).unwrap().is_empty());
    assert_eq!(packets.due(), 80_000);
    assert!(packets.silence(79_999).unwrap().is_empty());
    // Blocks at 10 to 40 ms are lost: the one at 50 ms ends the third packet.
    assert_eq!(times(&packets.push(&tone(50_000)).unwrap()), [0, 20, 40]);
    // The next is late: silence takes its place, and only what comes after that is sent.
    assert_eq!(times(&packets.silence(140_000).unwrap()), [60]);
    assert!(packets.push(&tone(60_000)).unwrap().is_empty());
    assert!(packets.push(&tone(70_000)).unwrap().is_empty());
    assert!(packets.push(&tone(80_000)).unwrap().is_empty());
    assert_eq!(times(&packets.push(&tone(90_000)).unwrap()), [80]);
}

#[test]
fn after_200_ms_the_track_stops_and_goes_on_with_the_time_that_passed() {
    let mut packets = Packets::new().unwrap();
    packets.push(&tone(0)).unwrap();
    assert_eq!(times(&packets.push(&tone(10_000)).unwrap()), [0]);
    let silent = packets.silence(5_000_000).unwrap();
    assert_eq!(
        times(&silent),
        [20, 40, 60, 80, 100, 120, 140, 160, 180, 200]
    );
    assert!(silent.iter().skip(2).all(|packet| packet.data.len() < 20));
    assert_eq!(packets.due(), 5_400_000);
    assert!(packets.silence(5_399_999).unwrap().is_empty());
    packets.push(&tone(7_000_000)).unwrap();
    let again = packets.push(&tone(7_010_000)).unwrap();
    assert_eq!(times(&again), [7_000]);
    assert!(again[0].starts);
    // Without a call in between, a long hole is no silence either.
    packets.push(&tone(7_020_000)).unwrap();
    assert!(packets.push(&tone(9_000_000)).unwrap().is_empty());
    assert_eq!(times(&packets.push(&tone(9_010_000)).unwrap()), [9_000]);
}

#[test]
fn a_track_with_nothing_to_play_says_that_it_is_there() {
    let mut packets = Packets::new().unwrap();
    let mut sent = Vec::new();
    // Called whenever something is due, as the stream does, from its first moment on.
    let mut now = 1_000_000;
    while now < 3_000_000 {
        assert!(packets.due() <= now);
        sent.extend(packets.silence(now).unwrap());
        now = packets.due();
    }
    assert_eq!(times(&sent), [920, 1_320, 1_720, 2_120, 2_520]);
    assert!(
        sent.iter()
            .all(|packet| packet.data.len() < 20 && !packet.starts)
    );
    // The first block was under way when the last of them was sent: what that one covers is left out.
    assert!(packets.push(&tone(2_530_000)).unwrap().is_empty());
    let mut first = packets.push(&tone(2_540_000)).unwrap();
    first.extend(packets.push(&tone(2_550_000)).unwrap());
    assert_eq!(times(&first), [2_540]);
    assert!(first[0].starts);
}
