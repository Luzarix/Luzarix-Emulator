// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a server answers to an offer of several codecs, and units of every codec through WebRTC and back.

use std::thread;
use std::time::{Duration, Instant};

use luz_platform::shared::monotonic_us;
use whep::MediaMtx;
use whip::{Server, Sound, serve_codecs};

use super::*;
use crate::whip::{Offer, Refused};
use crate::{Options, sound};

#[allow(dead_code, reason = "the tests of whole streams use the rest")]
#[path = "../tests/whep/mod.rs"]
mod whep;
#[allow(dead_code, reason = "the tests of whole streams use the rest")]
#[path = "../tests/whip/mod.rs"]
mod whip;

const WAIT: Duration = Duration::from_secs(10);

/// A grey picture of 64 × 64 from libaom, and one that follows it.
const AV1_KEY: [u8; 27] = [
    0x12, 0x00, 0x0a, 0x0a, 0x00, 0x00, 0x00, 0x02, 0xaf, 0xff, 0x9b, 0x5f, 0x20, 0x08, 0x32, 0x0b,
    0x10, 0x00, 0xae, 0x00, 0x00, 0x02, 0x40, 0x00, 0x00, 0x03, 0xae,
];
const AV1_NEXT: [u8; 21] = [
    0x12, 0x00, 0x32, 0x11, 0x30, 0x03, 0xc0, 0x80, 0x00, 0x00, 0x06, 0xe4, 0x00, 0x00, 0x02, 0xc0,
    0x00, 0x20, 0x00, 0x99, 0x10,
];

fn offer<'a>(url: &'a str, codecs: &'a [Codec]) -> Offer<'a> {
    Offer {
        url,
        token: None,
        only: None,
        codecs,
        sound: false,
    }
}

fn posts(server: &Server) -> Vec<String> {
    let requests = server.requests.try_iter();
    let posts = requests.filter(|(method, _)| method == "POST");
    posts.map(|(_, body)| body).collect()
}

#[test]
fn the_answer_decides_among_what_was_offered() {
    use Codec::{Av1, H264, Hevc};
    let cases: [(&[Codec], &'static [Codec], &[Codec]); 6] = [
        (&Codec::ALL, &[Av1, Hevc, H264], &[Av1, Hevc, H264]),
        (&Codec::ALL, &[H264], &[H264]),
        (&Codec::ALL, &[H264, Hevc], &[H264, Hevc]),
        (&[Hevc, H264], &[Av1, Hevc, H264], &[Hevc, H264]),
        (&[Hevc], &[Hevc, H264], &[Hevc]),
        (&[H264], &[Av1, Hevc, H264], &[H264]),
    ];
    for (ours, theirs, agreed) in cases {
        let server = serve_codecs(Sound::Takes, theirs);
        let session = Session::connect(&offer(&server.url, ours)).unwrap();
        assert_eq!(session.codecs(), agreed, "{ours:?} to {theirs:?}");
        session.close();
        let offered = posts(&server).remove(0);
        let at = |codec| match codec {
            Av1 => offered.find("AV1/90000"),
            Hevc => offered.find("H265/90000"),
            H264 => offered.find("H264/90000"),
        };
        let places: Vec<_> = ours.iter().map(|&codec| at(codec).unwrap()).collect();
        assert!(places.is_sorted(), "{offered}");
        assert_eq!(Codec::ALL.into_iter().filter_map(at).count(), ours.len());
    }
}

#[test]
fn a_server_that_takes_no_codec_is_told_apart() {
    let cases: [(&[Codec], &'static [Codec], &str); 2] = [
        (&[Codec::Hevc], &[Codec::H264], "HEVC"),
        (&Codec::ALL, &[], "AV1, HEVC, H.264"),
    ];
    for (ours, theirs, named) in cases {
        let server = serve_codecs(Sound::Takes, theirs);
        let refused = Session::connect(&offer(&server.url, ours)).err();
        let expected = format!("the WHIP server refused the picture as {named}");
        assert_eq!(refused, Some(Refused::Codecs(expected)));
        let methods: Vec<_> = server
            .requests
            .try_iter()
            .map(|(method, _)| method)
            .collect();
        assert_eq!(methods, ["POST", "DELETE"], "the server keeps nothing");
    }
}

fn options(url: &str) -> Options {
    Options {
        ring: String::new(),
        url: url.into(),
        token: None,
        only: None,
        codec: None,
        fps: 30,
        bitrate: 1_000_000,
        sound: Some("the device's pipe".into()),
    }
}

/// The second offer is about the sound: it has the same codecs, and there is none when the codecs were the matter.
#[test]
fn an_offer_without_sound_keeps_the_codecs() {
    let ours = [Codec::Hevc, Codec::H264];
    let server = serve_codecs(Sound::FailsAt, &[Codec::Hevc, Codec::H264]);
    let (session, reason) = sound::connect(&options(&server.url), &ours).unwrap();
    assert_eq!(session.codecs(), ours);
    let reason = reason.unwrap();
    assert!(reason.contains("one track, please"), "{reason}");
    let offers = posts(&server);
    let sounds: Vec<_> = offers.iter().map(|sdp| sdp.contains("m=audio")).collect();
    assert_eq!(sounds, [true, false]);
    assert!(
        offers
            .iter()
            .all(|sdp| sdp.contains("H265") && sdp.contains("H264"))
    );

    let server = serve_codecs(Sound::Takes, &[Codec::H264]);
    let refused = sound::connect(&options(&server.url), &[Codec::Hevc]).err();
    assert!(refused.unwrap().contains("HEVC"));
    assert_eq!(posts(&server).len(), 1, "it would be refused again");
}

/// Lets the session work for `time`.
fn work(session: &mut Session, time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        let wake = session.flush().unwrap();
        session.receive(wake.min(end)).unwrap();
    }
}

fn connected(offer: &Offer, codec: Codec) -> Session {
    let mut session = Session::connect(offer).unwrap();
    session.send_as(codec).unwrap();
    let end = Instant::now() + WAIT;
    while !session.connected {
        assert!(Instant::now() < end, "no connection");
        work(&mut session, Duration::from_millis(10));
    }
    session
}

/// A key frame of `codec` that needs several datagrams.
fn large(codec: Codec) -> Vec<u8> {
    let body: Vec<u8> = (0..5_000u32).map(|i| (i % 251) as u8 | 1).collect();
    let nal = |head: &[u8], body: &[u8]| [&[0, 0, 0, 1], head, body].concat();
    match codec {
        Codec::H264 => [
            nal(&[0x67], &[0x4d, 0, 0x1f, 9]),
            nal(&[0x68], &[0xee, 9]),
            nal(&[0x65], &body),
        ]
        .concat(),
        Codec::Hevc => [
            nal(&[0x40, 1], &[7; 20]),
            nal(&[0x42, 1], &[8; 30]),
            nal(&[0x44, 1], &[9; 5]),
            nal(&[0x26, 1], &body),
        ]
        .concat(),
        // The sequence header of the small picture, and a frame of 5001 bytes.
        Codec::Av1 => [&AV1_KEY[2..14], &[0x32, 0x89, 0x27, 0x10], &body].concat(),
    }
}

#[test]
fn units_of_every_codec_arrive_as_they_were_sent() {
    const TAKES: [&[Codec]; 3] = [&[Codec::Av1], &[Codec::Hevc], &[Codec::H264]];
    for (codec, takes) in Codec::ALL.into_iter().zip(TAKES) {
        let unit = large(codec);
        assert!(codec.is_key(&unit), "{}", codec.name());
        let server = serve_codecs(Sound::Takes, takes);
        let mut session = connected(&offer(&server.url, &Codec::ALL), codec);
        for _ in 0..3 {
            session.write_picture(monotonic_us(), unit.clone()).unwrap();
            work(&mut session, Duration::from_millis(50));
        }
        let arrived = server.media.recv_timeout(WAIT).expect("a picture");
        assert!(arrived.data == unit, "{}: {:?}", codec.name(), arrived.data);
        session.close();
    }
}

/// The one codec this computer may have no encoder for, with pictures of another: they pass a real server.
#[test]
#[ignore = "needs MediaMTX: LUZ_MEDIAMTX=<the program>"]
fn a_player_of_mediamtx_gets_av1() {
    let server = MediaMtx::start();
    let mut session = connected(&offer(&server.url("whip"), &Codec::ALL), Codec::Av1);
    assert_eq!(session.codecs()[0], Codec::Av1, "the first of the offer");
    let mut show = |unit: &[u8]| {
        session
            .write_picture(monotonic_us(), unit.to_vec())
            .unwrap();
        work(&mut session, Duration::from_millis(40));
    };
    show(&AV1_KEY);
    show(&AV1_NEXT);
    thread::sleep(Duration::from_millis(200));
    let media = server.play();
    for _ in 0..50 {
        show(&AV1_KEY);
        show(&AV1_NEXT);
    }
    let pictures: Vec<_> = media.try_iter().collect();
    println!("{} pictures of {}", pictures.len(), 100);
    assert!(
        pictures
            .iter()
            .any(|picture| Codec::Av1.is_key(&picture.data))
    );
}
