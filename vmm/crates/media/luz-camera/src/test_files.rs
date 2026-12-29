// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Small pictures and videos the tests make themselves.

/// The header of an uncompressed picture of 24 bits a pixel.
fn bitmap_info(width: u32, height: u32) -> Vec<u8> {
    let mut info = Vec::new();
    for number in [
        40,
        width,
        height,
        1 | 24 << 16,
        0,
        width * height * 3,
        0,
        0,
        0,
        0,
    ] {
        info.extend(number.to_le_bytes());
    }
    info
}

/// A grey BMP.
pub fn bitmap(width: u32, height: u32, grey: u8) -> Vec<u8> {
    let pixels = vec![grey; (width * height * 3) as usize];
    let mut bytes = b"BM".to_vec();
    for number in [54 + pixels.len() as u32, 0, 54] {
        bytes.extend(number.to_le_bytes());
    }
    [bytes, bitmap_info(width, height), pixels].concat()
}

fn chunk(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let length = (content.len() as u32).to_le_bytes();
    [&name[..], &length, content].concat()
}

const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
const PICTURE_SIZE: u32 = WIDTH * HEIGHT * 3;

fn words(numbers: &[u32]) -> Vec<u8> {
    let bytes = numbers.iter().flat_map(|number| number.to_le_bytes());
    bytes.collect()
}

/// What an AVI of `count` pictures, `rate` a second, says of itself.
fn film_header(count: u32, rate: u32) -> Vec<u8> {
    let (a_second, bytes_a_second) = (1_000_000 / rate, PICTURE_SIZE * rate);
    let main = [
        words(&[a_second, bytes_a_second, 0, 0x10, count, 0, 1]),
        words(&[PICTURE_SIZE, WIDTH, HEIGHT, 0, 0, 0, 0]),
    ];
    let stream = [
        b"vidsDIB ".to_vec(),
        words(&[0, 0, 0, 1, rate, 0, count, PICTURE_SIZE]),
        words(&[u32::MAX, 0, 0, HEIGHT << 16 | WIDTH]),
    ];
    let described = [
        &b"strl"[..],
        &chunk(b"strh", &stream.concat()),
        &chunk(b"strf", &bitmap_info(WIDTH, HEIGHT)),
    ];
    let header = [
        &b"hdrl"[..],
        &chunk(b"avih", &main.concat()),
        &chunk(b"LIST", &described.concat()),
    ];
    header.concat()
}

/// An uncompressed AVI of 64 × 48 with one grey picture per number, `rate` a second.
pub fn film(greys: &[u8], rate: u32) -> Vec<u8> {
    let (mut pictures, mut index) = (b"movi".to_vec(), Vec::new());
    for grey in greys {
        index.extend(b"00db");
        index.extend(words(&[0x10, pictures.len() as u32, PICTURE_SIZE]));
        pictures.extend(chunk(b"00db", &vec![*grey; PICTURE_SIZE as usize]));
    }
    let content = [
        b"AVI ".to_vec(),
        chunk(b"LIST", &film_header(greys.len() as u32, rate)),
        chunk(b"LIST", &pictures),
        chunk(b"idx1", &index),
    ];
    chunk(b"RIFF", &content.concat())
}
