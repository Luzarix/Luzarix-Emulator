// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A writer and readers in one process: frames, wake-ups, overwritten frames, close, texture frames.

#![cfg(windows)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use luz_frames::{Format, FrameReader, FrameWriter, TextureSet};

static COUNT: AtomicU32 = AtomicU32::new(0);

fn unique(tag: &str) -> String {
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    format!(
        r"Local\luzarix-frames-test-{tag}-{}-{count}",
        std::process::id()
    )
}

fn frame(width: u32, height: u32, value: u8) -> Vec<u8> {
    vec![value; (width * height * 4) as usize]
}

#[test]
fn frames_reach_a_subscribed_reader() {
    let name = unique("reach");
    let mut writer = FrameWriter::create(&name, 64, 32).expect("writer");
    let mut reader = FrameReader::open(&name).expect("reader");
    reader.subscribe().expect("subscribe");
    assert!(reader.newest().is_none());
    for value in 1..=5u8 {
        writer
            .publish(&frame(64, 32, value), 64 * 4)
            .expect("publish");
        assert!(reader.wait(u64::from(value) - 1, Duration::from_secs(1)));
        let meta = reader.newest().expect("frame");
        assert_eq!(
            (meta.frame, meta.width, meta.height, meta.stride),
            (u64::from(value), 64, 32, 256)
        );
        assert_eq!(meta.format, Format::Xb24);
        let mut pixels = Vec::new();
        assert!(reader.copy_pixels(&meta, &mut pixels));
        assert!(pixels.iter().all(|byte| *byte == value));
    }
}

#[test]
fn a_frame_overwritten_while_read_is_detected() {
    let name = unique("torn");
    let mut writer = FrameWriter::create(&name, 16, 16).expect("writer");
    let reader = FrameReader::open(&name).expect("reader");
    writer.publish(&frame(16, 16, 1), 64).expect("publish");
    let meta = reader.newest().expect("frame");
    // Three more frames reuse every slot, the newest one's too.
    for value in 2..=4 {
        writer.publish(&frame(16, 16, value), 64).expect("publish");
    }
    assert!(!reader.still_valid(&meta));
    assert_eq!(reader.newest().expect("frame").frame, 4);
}

#[test]
fn rows_with_padding_are_packed() {
    let name = unique("stride");
    let mut writer = FrameWriter::create(&name, 2, 2).expect("writer");
    let reader = FrameReader::open(&name).expect("reader");
    let mut padded = vec![0u8; 16 * 2];
    padded[..8].fill(7);
    padded[16..24].fill(9);
    writer.publish(&padded, 16).expect("publish");
    let mut pixels = Vec::new();
    let meta = reader.newest().expect("frame");
    assert!(reader.copy_pixels(&meta, &mut pixels));
    assert_eq!(pixels, [[7u8; 8], [9u8; 8]].concat());
}

#[test]
fn closing_the_writer_is_seen() {
    let name = unique("close");
    let writer = FrameWriter::create(&name, 8, 8).expect("writer");
    let mut reader = FrameReader::open(&name).expect("reader");
    reader.subscribe().expect("subscribe");
    assert!(!reader.closed());
    drop(writer);
    assert!(reader.closed());
}

#[test]
fn several_readers_subscribe() {
    let name = unique("many");
    let mut writer = FrameWriter::create(&name, 8, 8).expect("writer");
    let mut readers: Vec<FrameReader> = (0..3)
        .map(|_| FrameReader::open(&name).expect("reader"))
        .collect();
    for reader in &mut readers {
        reader.subscribe().expect("subscribe");
    }
    writer.publish(&frame(8, 8, 3), 32).expect("publish");
    for reader in &readers {
        assert!(reader.wait(0, Duration::from_secs(1)));
    }
}

#[test]
fn an_unknown_mapping_is_refused() {
    assert!(FrameReader::open(&unique("missing")).is_err());
}

fn texture_set() -> TextureSet {
    TextureSet {
        adapter_luid: 0x1234_5678_9abc,
        dxgi_format: 28,
        count: 3,
        width: 64,
        height: 32,
    }
}

#[test]
fn texture_frames_reach_a_texture_consumer_without_pixels() {
    let name = unique("texture");
    let mut writer = FrameWriter::create(&name, 64, 32).expect("writer");
    let mut reader = FrameReader::open(&name).expect("reader");
    assert!(reader.textures().is_none());
    assert!(reader.subscribe_textures().is_err());
    writer.enable_textures(texture_set());
    assert_eq!(reader.textures(), Some(texture_set()));
    reader.subscribe_textures().expect("subscribe");
    assert!(!writer.wants_pixels());
    for frame_number in 1..=4u64 {
        let texture = (frame_number % 3) as u32;
        writer
            .publish_texture(texture, frame_number * 10, None)
            .expect("publish");
        assert!(reader.wait(frame_number - 1, Duration::from_secs(1)));
        let meta = reader.newest().expect("frame");
        assert_eq!(meta.frame, frame_number);
        assert_eq!(
            (meta.texture, meta.fence_value),
            (Some(texture), frame_number * 10)
        );
        assert_eq!((meta.stride, meta.width, meta.height), (0, 64, 32));
        assert!(meta.is_empty());
    }
    assert!(writer.publish_texture(3, 50, None).is_err());
}

#[test]
fn a_pixel_consumer_keeps_the_pixels_coming() {
    let name = unique("mixed");
    let mut writer = FrameWriter::create(&name, 16, 8).expect("writer");
    writer.enable_textures(TextureSet {
        width: 16,
        height: 8,
        ..texture_set()
    });
    let mut textures = FrameReader::open(&name).expect("reader");
    textures.subscribe_textures().expect("subscribe");
    {
        let mut pixels = FrameReader::open(&name).expect("reader");
        pixels.subscribe().expect("subscribe");
        assert!(writer.wants_pixels());
        writer
            .publish_texture(1, 7, Some((&frame(16, 8, 9), 64)))
            .expect("publish");
        let meta = pixels.newest().expect("frame");
        assert_eq!(
            (meta.stride, meta.texture, meta.fence_value),
            (64, Some(1), 7)
        );
        let mut copy = Vec::new();
        assert!(pixels.copy_pixels(&meta, &mut copy));
        assert!(copy.iter().all(|byte| *byte == 9));
    }
    // The pixel reader is gone: its entry is free again and only textures are needed.
    assert!(!writer.wants_pixels());
}

#[test]
fn a_pixel_writer_publishes_no_textures() {
    let name = unique("plain");
    let mut writer = FrameWriter::create(&name, 8, 8).expect("writer");
    let reader = FrameReader::open(&name).expect("reader");
    assert!(writer.wants_pixels());
    assert!(writer.publish_texture(0, 1, None).is_err());
    writer.publish(&frame(8, 8, 3), 32).expect("publish");
    let meta = reader.newest().expect("frame");
    assert_eq!((meta.texture, meta.fence_value, meta.stride), (None, 0, 32));
}

#[test]
fn a_ninth_reader_is_told_how_many_there_may_be() {
    let name = unique("full");
    let _writer = FrameWriter::create(&name, 8, 8).expect("writer");
    let readers: Vec<FrameReader> = (0..8)
        .map(|_| {
            let mut reader = FrameReader::open(&name).expect("reader");
            reader.subscribe().expect("subscribe");
            reader
        })
        .collect();
    let mut ninth = FrameReader::open(&name).expect("reader");
    let said = ninth.subscribe().expect_err("no entry").to_string();
    assert!(
        said.contains("8 readers") && said.contains("stop a stream"),
        "{said}"
    );
    drop(readers);
    ninth.subscribe().expect("an entry is free again");
}
