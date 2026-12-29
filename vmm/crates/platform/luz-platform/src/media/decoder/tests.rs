// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Real streams through the graphics card (`tests/video/make_streams.py`: 24 pictures of 320 x 180, luma 24 + 8 n).
//! A computer that does not decode a format skips its test.
#![allow(clippy::unwrap_used)]

use super::*;

const PICTURES: i64 = 24;

/// The access units of an IVF file with their times.
fn units(codec: Codec) -> Vec<(i64, Vec<u8>)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/video");
    let file = std::fs::read(format!("{folder}/{}.ivf", codec.name())).unwrap();
    let mut rest = &file[32..];
    let mut units = Vec::new();
    while !rest.is_empty() {
        let size = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        let time = i64::from_le_bytes(rest[4..12].try_into().unwrap());
        units.push((time, rest[12..12 + size].to_vec()));
        rest = &rest[12 + size..];
    }
    units
}

fn decoder(codec: Codec) -> Option<VideoDecoder> {
    if !hardware_codecs().unwrap_or_default().contains(&codec) {
        return None;
    }
    Some(VideoDecoder::open(codec, 320, 180).unwrap())
}

/// Every picture has the time of its own access unit, comes in the order it is shown and looks as it was made.
fn check(pictures: &[Picture]) {
    let times: Vec<i64> = pictures.iter().map(|picture| picture.time).collect();
    assert_eq!(times, (0..PICTURES).collect::<Vec<_>>());
    for picture in pictures {
        assert_eq!((picture.width, picture.height), (320, 180));
        assert_eq!(picture.nv12.len(), 320 * 180 * 3 / 2);
        let (luma, chroma) = picture.nv12.split_at(320 * 180);
        let wanted = 24 + 8 * picture.time;
        let near = |value: &u8, wanted: i64| (i64::from(*value) - wanted).abs() <= 4;
        assert!(luma.iter().all(|value| near(value, wanted)), "{wanted}");
        assert!(chroma.iter().all(|value| near(value, 128)));
    }
}

fn plays(codec: Codec) {
    let Some(mut decoder) = decoder(codec) else {
        return;
    };
    let mut pictures = Vec::new();
    for (time, unit) in units(codec) {
        decoder
            .decode(&unit, time, &mut |picture| pictures.push(picture))
            .unwrap();
    }
    let before_the_end = pictures.len() as i64;
    decoder
        .drain(&mut |picture| pictures.push(picture))
        .unwrap();
    check(&pictures);
    // Android gives a decoder a few buffers only: pictures may not pile up inside.
    let inside = PICTURES - before_the_end;
    assert!(inside <= if codec.reorders() { 4 } else { 1 }, "{inside}");
}

#[test]
fn h264_with_b_pictures() {
    plays(Codec::Avc);
}

#[test]
fn hevc_with_b_pictures() {
    plays(Codec::Hevc);
}

#[test]
fn vp9() {
    plays(Codec::Vp9);
}

#[test]
fn av1() {
    plays(Codec::Av1);
}

#[test]
fn a_flushed_decoder_plays_from_the_next_key_picture() {
    let Some(mut decoder) = decoder(Codec::Avc) else {
        return;
    };
    for (time, unit) in units(Codec::Avc).into_iter().take(9) {
        decoder.decode(&unit, time, &mut |_| ()).unwrap();
    }
    decoder.flush().unwrap();
    let mut pictures = Vec::new();
    for (time, unit) in units(Codec::Avc) {
        let shown = &mut |picture| pictures.push(picture);
        decoder.decode(&unit, time, shown).unwrap();
    }
    decoder
        .drain(&mut |picture| pictures.push(picture))
        .unwrap();
    check(&pictures);
}

/// Apps and web pages choose the bytes: garbage may end the stream with an error, never this process.
#[test]
fn garbage_is_an_error_or_nothing() {
    let Some(mut decoder) = decoder(Codec::Avc) else {
        return;
    };
    let mut seen = 0;
    for seed in 0..50u32 {
        let mut state = seed + 1;
        let mut unit = vec![0, 0, 0, 1, 0x65];
        unit.extend((0..400).map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 16) as u8
        }));
        if decoder.decode(&unit, 0, &mut |_| seen += 1).is_err() {
            break;
        }
    }
    assert_eq!(seen, 0);
}

#[test]
fn sizes_have_limits() {
    assert!(check_size(1920, 1080).is_ok() && check_size(1080, 1920).is_ok());
    assert!(check_size(4096, 2304).is_ok());
    assert!(check_size(8192, 16).is_err() && check_size(4096, 4096).is_err());
    assert!(check_size(0, 100).is_err() && check_size(u32::MAX, u32::MAX).is_err());
}
