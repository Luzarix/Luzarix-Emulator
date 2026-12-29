// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Picture and sound of a device made by the test, through the whole stream to a WHIP server and back (ADR 0043).
#![cfg(windows)]

mod device;
mod whep;
mod whip;

use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use device::{Device, WAIT, share_of_tone};
use luz_stream::{End, Options, Stream, Update};
use opus_pure::OpusDecoder;
use whep::MediaMtx;
use whip::{Media, Server, Sound, serve};

/// A sound has the time of its arrival in the runtime, which a busy computer delays a little.
const IN_STEP_US: u64 = 100_000;

fn start(url: &str, device: &Device, sound: bool) -> (Stream, Receiver<Update>) {
    let options = Options {
        ring: device.ring.clone(),
        url: url.into(),
        token: None,
        only: None,
        codec: None,
        fps: 30,
        bitrate: 1_000_000,
        sound: sound.then(|| device.sound.endpoint().to_string()),
    };
    let (sends, updates) = channel();
    let stream = Stream::start(options, move |update| {
        let _ = sends.send(update);
    });
    (stream, updates)
}

fn next(updates: &Receiver<Update>) -> Update {
    // The encoders are tried before the first stream: a while on a busy computer.
    updates.recv_timeout(12 * WAIT).expect("an update")
}

fn next_sound(server: &Server) -> Media {
    let media = server.media.recv_timeout(WAIT).expect("sound");
    assert!(media.sound, "the screen stood still");
    media
}

/// A stopped track says now and then that it is there: silence in a few bytes.
fn is_silent(media: &Media) -> bool {
    media.sound && media.data.len() < 20
}

/// How many of the packets are the tone the device plays. Their times have to rise.
fn tones(sound: &[Media]) -> usize {
    let mut decoder = OpusDecoder::new(48_000, 2).expect("Opus");
    assert!(sound.is_sorted_by(|a, b| a.time_us < b.time_us));
    let tone = |packet: &&Media| {
        let mut part = vec![0.0; 1_920];
        let decoded = decoder.decode(&packet.data, 960, &mut part);
        assert_eq!(decoded.expect("a packet of 20 ms"), 960);
        // Packet by packet: where this computer was too busy to play in time, silence is in between.
        share_of_tone(&part) > 0.95
    };
    sound.iter().filter(tone).count()
}

/// Lets the device play a tone for 2 s until enough of it arrived, and the silence after it: when the last one began, and
/// the time of its first packet. A busy computer does not play in time, and what is late is silence.
fn play_tone(server: &Server, device: &mut Device) -> (u64, u64) {
    let mut tone = 0;
    for _ in 0..5 {
        let played = device.play(Duration::from_secs(2));
        let mut first = next_sound(server);
        while is_silent(&first) {
            first = next_sound(server);
        }
        let mut sound = vec![first];
        sound.extend((1..95).map(|_| next_sound(server)));
        tone += tones(&sound);
        thread::sleep(Duration::from_millis(500));
        while server.media.try_recv().is_ok() {}
        if tone > 30 {
            return (played, sound[0].time_us);
        }
    }
    panic!("{tone} of 475 packets are the tone that was played");
}

/// Shows pictures until one has arrived (an encoder and a receiver may each hold one back): when each was shown, and the
/// one that arrived.
fn next_picture(server: &Server, device: &mut Device) -> (Vec<u64>, Media) {
    let (end, mut shown) = (Instant::now() + 2 * WAIT, Vec::new());
    while Instant::now() < end {
        shown.push(device.show());
        thread::sleep(Duration::from_millis(200));
        if let Some(picture) = server.media.try_iter().find(|media| !media.sound) {
            return (shown, picture);
        }
    }
    panic!("no picture of {} arrived", shown.len());
}

#[test]
fn the_tone_a_device_plays_arrives_in_step_with_its_picture() {
    let (server, mut device) = (serve(Sound::Takes), Device::with("tone"));
    device.show();
    let (stream, updates) = start(&server.url, &device, true);
    assert!(matches!(next(&updates), Update::Source { .. }));
    assert_eq!(next(&updates), Update::Live);
    next_picture(&server, &mut device);
    device.until_heard();
    // Until the last pictures are through.
    let mut last = Instant::now();
    while last.elapsed() < Duration::from_millis(500) {
        let media = server.media.recv_timeout(Duration::from_millis(100));
        if media.is_ok_and(|media| !is_silent(&media)) {
            last = Instant::now();
        }
    }
    // The screen stands still from now on, and the sound goes on.
    let (played, sounded) = play_tone(&server, &mut device);

    // Nothing plays: the track stopped and only says that it is there. The next sound carries the time that passed, on the
    // clock of the picture.
    thread::sleep(Duration::from_millis(1_300));
    let meanwhile: Vec<Media> = server.media.try_iter().collect();
    assert!(meanwhile.iter().all(is_silent) && (1..=5).contains(&meanwhile.len()));
    let (shown, picture) = next_picture(&server, &mut device);
    let again = device.play(Duration::from_millis(200));
    let mut rest = server.media.iter();
    // After a lost datagram the receiver holds what followed it back until now.
    let old = sounded + 2_600_000;
    let first = rest.find(|media| media.sound && !is_silent(media) && media.time_us > old);
    let first = first.expect("sound again");
    let passed = first.time_us - sounded;
    assert!(passed.abs_diff(again - played) < IN_STEP_US, "{passed}");
    let before = first.time_us - picture.time_us;
    let fits = |at: &u64| before.abs_diff(again - at) < IN_STEP_US;
    assert!(shown.iter().any(fits), "{before} {again} {shown:?}");
    stream.stop();
    let end = Update::Ended {
        end: End::Stopped,
        error: None,
    };
    assert_eq!(next(&updates), end);
    device.until_alone();
}

#[test]
fn a_server_without_sound_gets_the_picture() {
    for (kind, offers) in [(Sound::Refuses, 1), (Sound::FailsAt, 2)] {
        let (server, mut device) = (serve(kind), Device::with(&format!("refused-{offers}")));
        device.show();
        let (stream, updates) = start(&server.url, &device, true);
        assert!(matches!(next(&updates), Update::Source { .. }));
        let Update::NoSound { reason } = next(&updates) else {
            panic!("the refusal is told");
        };
        assert!(reason.contains("refused"), "{reason}");
        assert_eq!(next(&updates), Update::Live);
        next_picture(&server, &mut device);
        assert_eq!(device.sound.listening(), 0, "nobody listens for nothing");
        stream.stop();
        assert!(matches!(next(&updates), Update::Ended { .. }));
        let requests: Vec<_> = server.requests.try_iter().collect();
        let posts = requests.iter().filter(|(method, _)| method == "POST");
        assert_eq!(posts.count(), offers);
    }
}

#[test]
fn a_stream_that_was_not_asked_for_sound_offers_none() {
    let (server, mut device) = (serve(Sound::Takes), Device::with("picture"));
    device.show();
    let (stream, updates) = start(&server.url, &device, false);
    assert!(matches!(next(&updates), Update::Source { .. }));
    assert_eq!(next(&updates), Update::Live);
    next_picture(&server, &mut device);
    let (_, offer) = server.requests.try_recv().expect("the offer");
    assert!(offer.contains("m=video") && !offer.contains("m=audio"));
    assert!(!offer.to_ascii_lowercase().contains("opus"));
    stream.stop();
    assert!(matches!(next(&updates), Update::Ended { .. }));
}

#[test]
fn a_device_that_gives_no_sound_costs_the_sound_only() {
    let (server, mut device) = (serve(Sound::Takes), Device::with("mute"));
    device.show();
    let options = Options {
        ring: device.ring.clone(),
        url: server.url.clone(),
        token: None,
        only: None,
        codec: None,
        fps: 30,
        bitrate: 1_000_000,
        sound: Some(r"\\.\pipe\luz-stream-test-nobody".into()),
    };
    let (sends, updates) = channel();
    let stream = Stream::start(options, move |update| {
        let _ = sends.send(update);
    });
    assert!(matches!(next(&updates), Update::Source { .. }));
    assert_eq!(next(&updates), Update::Live);
    let Update::NoSound { reason } = next(&updates) else {
        panic!("the missing sound is told");
    };
    assert!(reason.contains("gives no sound"), "{reason}");
    next_picture(&server, &mut device);
    stream.stop();
}

#[test]
#[ignore = "needs MediaMTX: LUZ_MEDIAMTX=<the program>"]
fn a_player_of_mediamtx_gets_picture_and_tone() {
    let (server, mut device) = (MediaMtx::start(), Device::with("mediamtx"));
    device.show();
    let (stream, updates) = start(&server.url("whip"), &device, true);
    assert!(matches!(next(&updates), Update::Source { .. }));
    assert_eq!(next(&updates), Update::Live);
    // Nothing plays yet when the server asks which tracks there are, for longer than it waits for one (2 s).
    device.show();
    let media = server.play();
    for _ in 0..6 {
        device.show();
        thread::sleep(Duration::from_millis(500));
    }
    for _ in 0..5 {
        device.show();
        device.play(Duration::from_millis(400));
    }
    let (sound, pictures): (Vec<Media>, Vec<Media>) = media.try_iter().partition(|m| m.sound);
    let tone = tones(&sound);
    println!(
        "{} pictures, {} packets of sound, {tone} are the tone",
        pictures.len(),
        sound.len()
    );
    assert!(!pictures.is_empty() && tone > 30);
    stream.stop();
    let ended = |update: &Update| {
        matches!(
            update,
            Update::Ended {
                end: End::Stopped,
                ..
            }
        )
    };
    assert!(updates.iter().any(|update| ended(&update)));
}
