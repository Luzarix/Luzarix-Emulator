// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Sessions with a decoder played by the test, and real streams through the graphics card where there is one.
#![allow(clippy::unwrap_used)]

use luz_platform::media::decoder::{Colour, hardware_codecs};

use super::*;

/// What the device got: (kind, id, bytes after the header).
type Told = (u8, u64, Vec<u8>);

fn message(kind: u8, flags: u8, id: u64, time: i64, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![kind, flags, 0, 0];
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(id.to_le_bytes());
    out.extend(time.to_le_bytes());
    out.extend(bytes);
    out
}

fn told(mut bytes: &[u8]) -> Vec<Told> {
    let mut all = Vec::new();
    while !bytes.is_empty() {
        let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let id = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        all.push((bytes[0], id, bytes[24..24 + size].to_vec()));
        bytes = &bytes[24 + size..];
    }
    all
}

/// Shows every unit at once but those that begin with `h` (hidden); `x` cannot be decoded, `L` is a large picture.
struct Played;

impl Decode for Played {
    fn decode(
        &mut self,
        unit: &[u8],
        time: i64,
        shown: &mut dyn FnMut(Picture),
    ) -> Result<(), String> {
        match unit[0] {
            b'x' => return Err("damaged".into()),
            b'h' => {}
            luma => {
                let (width, height) = if luma == b'L' { (640, 360) } else { (2, 2) };
                shown(Picture {
                    time,
                    width,
                    height,
                    colour: Colour::default(),
                    nv12: vec![luma; (width * height * 3 / 2) as usize],
                });
            }
        }
        Ok(())
    }

    fn drain(&mut self, _: &mut dyn FnMut(Picture)) -> Result<(), String> {
        Ok(())
    }

    fn flush(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn reuse(&mut self, _: Vec<u8>) {}
}

fn intake(bytes: Vec<u8>) -> Intake {
    Intake::start(io::Cursor::new(bytes)).unwrap()
}

fn play(asked: &[Vec<u8>]) -> (Vec<(u8, u64)>, Option<String>) {
    let mut sent = Vec::new();
    let mut from = intake(asked.concat());
    let end = run(&mut from, &mut sent, Codec::Vp9, &mut Played);
    let kinds = told(&sent).into_iter().map(|(kind, id, _)| (kind, id));
    (kinds.collect(), end.unwrap())
}

#[test]
fn every_unit_is_answered_once() {
    let (kinds, end) = play(&[
        message(1, 1, 1, 0, b"h"),
        message(1, 0, 2, 0, b"a"),
        message(1, 0, 3, 5, b"h"),
        message(1, 0, 4, 10, b"b"),
        message(1, 0, 5, 20, b"h"),
        message(2, 0, 6, 0, b""),
        message(1, 0, 7, 30, b"c"),
    ]);
    assert_eq!(kinds, [(1, 2), (2, 3), (1, 4), (2, 5), (3, 6), (1, 7)]);
    assert_eq!(end, None);
}

#[test]
fn what_a_flush_threw_away_is_not_answered() {
    let (kinds, _) = play(&[
        message(1, 0, 1, 0, b"h"),
        message(3, 0, 0, 0, b""),
        message(2, 0, 2, 0, b""),
    ]);
    assert_eq!(kinds, [(3, 2)]);
}

#[test]
fn a_damaged_stream_ends_with_its_reason() {
    let (kinds, end) = play(&[message(1, 0, 1, 0, b"x"), message(1, 0, 2, 0, b"a")]);
    assert_eq!(kinds, [(4, 0)]);
    assert_eq!(end.as_deref(), Some("damaged"));
}

/// crosvm hands on what the device sends in its order: that the device has room for the next picture is heard only when the
/// unit before it was read. So units are read also while a picture waits to be taken.
#[cfg(windows)]
#[test]
fn units_are_read_while_a_picture_waits() {
    use std::io::Read;
    use std::sync::mpsc;
    use std::time::Duration;

    use luz_platform::pipe::{PipeListener, PipeStream};

    let name = format!(r"\\.\pipe\luz-video-session-{}", std::process::id());
    let mut listener = PipeListener::bind(&name).unwrap();
    let (over, answers) = mpsc::channel();
    std::thread::spawn(move || {
        let device = PipeStream::connect(&name, Duration::from_secs(5)).unwrap();
        let (mut from, mut to) = device.split().unwrap();
        for id in 1..=6 {
            let unit = message(1, 0, id, id as i64 * 10, &[b'L'; 100_000]);
            to.write_all(&unit).unwrap();
        }
        to.write_all(&message(2, 0, 7, 0, b"")).unwrap();
        let mut got = vec![0; 6 * (24 + 16 + 640 * 360 * 3 / 2) + 24];
        from.read_exact(&mut got).unwrap();
        over.send(got).unwrap();
    });
    let (from, mut to) = listener.accept().unwrap().split().unwrap();
    let mut from = Intake::start(from).unwrap();
    std::thread::spawn(move || run(&mut from, &mut to, Codec::Vp9, &mut Played));
    let got = answers.recv_timeout(Duration::from_secs(20)).unwrap();
    let ids: Vec<u64> = told(&got).into_iter().map(|(_, id, _)| id).collect();
    assert_eq!(ids, (1..=7).collect::<Vec<_>>());
}

/// The streams of the decoder's own tests with numbers of units and the times of an app: every picture is the one of its
/// unit, in the order it is shown.
#[test]
fn real_streams_give_every_unit_its_picture() {
    let offered = hardware_codecs().unwrap_or_default();
    println!("decoded here: {offered:?}");
    for codec in offered {
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../platform/luz-platform/tests/video"
        );
        let file = std::fs::read(format!("{folder}/{}.ivf", codec.name())).unwrap();
        let (mut rest, mut asked, mut numbers) = (&file[32..], Vec::new(), Vec::new());
        while !rest.is_empty() {
            let size = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
            let number = i64::from_le_bytes(rest[4..12].try_into().unwrap());
            let id = 100 + numbers.len() as u64;
            numbers.push(number);
            let time = number * 33_333;
            asked.extend(message(1, 0, id, time, &rest[12..12 + size]));
            rest = &rest[12 + size..];
        }
        asked.extend(message(2, 0, 999, 0, b""));
        let mut sent = Vec::new();
        let mut decoder = VideoDecoder::open(codec, 320, 180).unwrap();
        assert_eq!(
            run(&mut intake(asked), &mut sent, codec, &mut decoder).unwrap(),
            None
        );
        let mut told = told(&sent);
        assert_eq!(told.pop().map(|(kind, id, _)| (kind, id)), Some((3, 999)));
        let shown: Vec<i64> = told
            .iter()
            .map(|(_, id, _)| numbers[*id as usize - 100])
            .collect();
        assert_eq!(shown, (0..24).collect::<Vec<_>>(), "{codec:?}");
        for ((kind, _, bytes), number) in told.iter().zip(shown) {
            assert_eq!((*kind, bytes.len()), (1, 16 + 320 * 180 * 3 / 2));
            let luma = i64::from(bytes[16 + 320 * 90 + 160]);
            assert!(
                (luma - (24 + 8 * number)).abs() <= 4,
                "{codec:?} {number}: {luma}"
            );
        }
    }
}
