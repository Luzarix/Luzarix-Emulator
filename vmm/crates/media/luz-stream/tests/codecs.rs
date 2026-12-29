// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The screen of a device made by the test in every codec this computer encodes, through the whole stream to a WHIP server
//! and back (ADR 0048). Without a hardware encoder H.264 is left.
#![cfg(windows)]

#[allow(dead_code, reason = "the tests of the sound use the rest")]
mod device;
#[allow(dead_code, reason = "the tests of the sound use the rest")]
mod whep;
#[allow(dead_code, reason = "the tests of the sound use the rest")]
mod whip;

use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use device::{Device, WAIT};
use luz_stream::{Codec, End, Options, Stream, Update, encoders};
use whep::MediaMtx;
use whip::{Media, Sound, serve_codecs};

/// Servers that take one codec.
const TAKES: [(Codec, &[Codec]); 3] = [
    (Codec::Av1, &[Codec::Av1]),
    (Codec::Hevc, &[Codec::Hevc]),
    (Codec::H264, &[Codec::H264]),
];

fn start(url: &str, device: &Device, codec: Option<Codec>) -> (Stream, Receiver<Update>) {
    let options = Options {
        ring: device.ring.clone(),
        url: url.into(),
        token: None,
        only: None,
        codec,
        fps: 30,
        bitrate: 1_000_000,
        sound: None,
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

/// The codec that is sent and its encoder, once the stream is live.
fn live(updates: &Receiver<Update>) -> (Codec, String, bool) {
    let update = next(updates);
    let Update::Source {
        textures: false,
        codec,
        encoder,
        hardware,
    } = update
    else {
        panic!("pixels, and an encoder: {update:?}");
    };
    assert_eq!(next(updates), Update::Live);
    (codec, encoder, hardware)
}

/// Shows pictures until `enough` have arrived.
fn pictures(
    media: &Receiver<Media>,
    device: &mut Device,
    enough: impl Fn(&[Media]) -> bool,
) -> Vec<Media> {
    let (end, mut arrived) = (Instant::now() + 2 * WAIT, Vec::new());
    while !enough(&arrived) {
        assert!(Instant::now() < end, "{} pictures arrived", arrived.len());
        device.show();
        thread::sleep(Duration::from_millis(50));
        arrived.extend(media.try_iter());
    }
    arrived
}

#[test]
fn every_codec_that_runs_here_arrives() {
    let runs = encoders::list(None);
    println!("{runs:?}");
    for (codec, takes) in TAKES {
        let mut device = Device::with(codec.word());
        device.show();
        let Some(listed) = runs.iter().find(|encoder| encoder.codec == codec) else {
            // Named, it is refused before the server hears of it.
            let server = serve_codecs(Sound::Takes, takes);
            let (_stream, updates) = start(&server.url, &device, Some(codec));
            let Update::Ended { end, error } = next(&updates) else {
                panic!("nothing encodes {}", codec.name());
            };
            assert!(end == End::Error && error.unwrap().contains(codec.name()));
            assert_eq!(server.requests.try_iter().count(), 0);
            continue;
        };
        for asked in [None, Some(codec)] {
            let server = serve_codecs(Sound::Takes, takes);
            let (stream, updates) = start(&server.url, &device, asked);
            let (sent, encoder, hardware) = live(&updates);
            let expected = (codec, &listed.name, listed.hardware);
            assert_eq!((sent, &encoder, hardware), expected);
            let arrived = pictures(&server.media, &mut device, |arrived| arrived.len() > 4);
            let keys = arrived.iter().map(|picture| codec.is_key(&picture.data));
            let keys: Vec<bool> = keys.collect();
            assert!(keys[0], "{asked:?}: it can be read from there: {keys:?}");
            assert!(arrived.is_sorted_by(|a, b| a.time_us < b.time_us));
            stream.stop();
            assert!(matches!(next(&updates), Update::Ended { .. }));
            let requests: Vec<_> = server.requests.try_iter().collect();
            let offers = requests.iter().filter(|(method, _)| method == "POST");
            assert_eq!(offers.count(), 1, "the server decides at once");
        }
    }
}

/// The last picture before the screen stands still is seen without a next one, in every codec, with its own time.
#[test]
fn a_still_screen_is_seen_as_it_is() {
    let runs = encoders::list(None);
    let runs = |codec| runs.iter().any(|encoder| encoder.codec == codec);
    for (codec, takes) in TAKES.into_iter().filter(|(codec, _)| runs(*codec)) {
        let server = serve_codecs(Sound::Takes, takes);
        let mut device = Device::with(&format!("still-{}", codec.word()));
        device.show();
        let (stream, updates) = start(&server.url, &device, Some(codec));
        live(&updates);
        pictures(&server.media, &mut device, |arrived| arrived.len() > 2);
        // Until the pictures before are through.
        while server
            .media
            .recv_timeout(Duration::from_millis(500))
            .is_ok()
        {}
        let mut shown = Vec::new();
        for _ in 0..2 {
            shown.push(device.show());
            thread::sleep(Duration::from_millis(1_000));
        }
        let arrived: Vec<u64> = server.media.try_iter().map(|media| media.time_us).collect();
        let [.., first, last] = arrived[..] else {
            panic!("{}: {arrived:?} of {shown:?}", codec.name());
        };
        let apart = (last - first).abs_diff(shown[1] - shown[0]);
        assert!(apart < 50_000, "{arrived:?} {shown:?}");
        stream.stop();
    }
}

#[test]
#[ignore = "needs MediaMTX: LUZ_MEDIAMTX=<the program>"]
fn a_player_of_mediamtx_gets_every_codec() {
    let server = MediaMtx::start();
    let asked = encoders::list(None).into_iter().map(|e| Some(e.codec));
    for asked in asked.chain([None]) {
        let mut device = Device::with(&format!("mediamtx-{asked:?}"));
        device.show();
        let (stream, updates) = start(&server.url("whip"), &device, asked);
        let (codec, encoder, _) = live(&updates);
        assert!(asked.is_none_or(|asked| asked == codec));
        for _ in 0..5 {
            device.show(); // the server knows its track once it has sent something
            thread::sleep(Duration::from_millis(50));
        }
        let media = server.play();
        // A player that comes later begins with the next key frame.
        let arrived = pictures(&media, &mut device, |arrived| {
            let keys = arrived.iter().filter(|picture| codec.is_key(&picture.data));
            keys.count() > 1
        });
        println!(
            "{asked:?}: {} from {encoder}, {} pictures",
            codec.name(),
            arrived.len()
        );
        let times: Vec<u64> = arrived.iter().map(|picture| picture.time_us).collect();
        assert!(times.is_sorted_by(|a, b| a < b), "{times:?}");
        stream.stop();
        let ended = |update: Update| {
            matches!(
                update,
                Update::Ended {
                    end: End::Stopped,
                    ..
                }
            )
        };
        assert!(updates.iter().any(ended));
    }
}
