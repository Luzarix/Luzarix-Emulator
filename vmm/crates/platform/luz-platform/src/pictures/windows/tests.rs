// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Pictures and a video this test writes itself. Webcams are listed only: a test turns none on.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Media::MediaFoundation::{
    MF_MT_VIDEO_ROTATION, MFCreateSinkWriterFromURL, MFVideoFormat_NV12,
};
use windows::core::HSTRING;

use super::super::{Footage, Picture, still, webcams};
use crate::media::Codec;
use crate::media::encoder::Settings;
use crate::media::mft::{encoded_type, video_type};
use crate::media::samples::sample;
use crate::media::session::{Session, check};

fn file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("luz-pictures-{}-{name}", std::process::id()))
}

/// Brightness at a place given in parts of ten of both sides.
fn at(picture: &Picture, across: usize, down: usize) -> u8 {
    let (x, y) = (picture.width() * across / 10, picture.height() * down / 10);
    picture.planes().0[y * picture.width() + x]
}

/// An uncompressed TIFF of 64 × 32, its left half white, with the EXIF orientation `held`.
fn tiff(held: u16) -> Vec<u8> {
    let (width, height) = (64u32, 32u32);
    let entries: [(u16, u16, u32); 9] = [
        (256, 3, width),
        (257, 3, height),
        (258, 3, 8),
        (259, 3, 1),
        (262, 3, 1),
        (273, 4, 8 + 2 + 9 * 12 + 4),
        (274, 3, held.into()),
        (278, 3, height),
        (279, 4, width * height),
    ];
    let mut bytes = b"II\x2a\0\x08\0\0\0".to_vec();
    bytes.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, value) in entries {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(kind.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend([0; 4]);
    for _ in 0..height {
        bytes.extend((0..width).map(|x| if x < width / 2 { 255 } else { 0 }));
    }
    bytes
}

#[test]
fn a_still_picture_stands_as_its_camera_was_held() {
    let path = file("held.tif");
    // Orientation -> size, then where it is white: the middle of the left, right, upper and lower half.
    let cases = [
        (1, (64, 32), [true, false, true, true]),
        (3, (64, 32), [false, true, true, true]),
        (6, (32, 64), [true, true, true, false]),
        (8, (32, 64), [true, true, false, true]),
    ];
    for (held, size, white) in cases {
        fs::write(&path, tiff(held)).expect("a test file");
        let picture = still(&path, 1280).expect("a picture");
        assert_eq!((picture.width(), picture.height()), size, "held {held}");
        let seen = if size.0 > size.1 {
            [at(&picture, 2, 5), at(&picture, 7, 5)]
        } else {
            [at(&picture, 5, 2), at(&picture, 5, 7)]
        };
        let expected = if size.0 > size.1 {
            [white[0], white[1]]
        } else {
            [white[2], white[3]]
        };
        assert_eq!(seen.map(|y| y > 200), expected, "held {held}: {seen:?}");
    }
    let small = still(&path, 16).expect("a picture");
    assert_eq!((small.width(), small.height()), (8, 16));
    fs::write(&path, "no picture").expect("a test file");
    assert!(still(&path, 1280).is_err());
    fs::remove_file(&path).expect("the test file");
    assert!(still(&path, 1280).is_err());
}

const FRAMES: i64 = 10;

/// A video of 10 pictures of 320 × 240 with a white left half, held turned by `rotation`.
fn write_video(path: &Path, rotation: u32) -> windows::core::Result<()> {
    let settings = Settings {
        codec: Codec::H264,
        width: 320,
        height: 240,
        fps: 10,
        bitrate: 1_000_000,
        gop: 10,
    };
    let mut picture = Picture::black(320, 240);
    for row in picture.planes_mut().0.as_chunks_mut::<320>().0 {
        row[..160].fill(235);
    }
    // SAFETY: a sink writer of ours, its types set before it begins and every sample ours.
    unsafe {
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, None)?;
        let coded = encoded_type(&settings).expect("a media type");
        coded.SetUINT32(&MF_MT_VIDEO_ROTATION, rotation)?;
        let stream = writer.AddStream(&coded)?;
        let plain = video_type(&MFVideoFormat_NV12, &settings).expect("a media type");
        writer.SetInputMediaType(stream, &plain, None)?;
        writer.BeginWriting()?;
        for index in 0..FRAMES {
            let sample = sample(picture.nv12(), index * 1_000_000, 1_000_000).expect("a sample");
            writer.WriteSample(stream, &sample)?;
        }
        writer.Finalize()
    }
}

#[test]
fn a_video_is_read_to_its_end_and_from_the_start_again() {
    let Ok(session) = Session::start() else {
        return;
    };
    let path = file("film.mp4");
    write_video(&path, 0).expect("a video");
    let mut footage = Footage::file(&path, 160).expect("an opened video");
    for round in 0..2 {
        let mut last = None;
        for index in 0..FRAMES {
            let (time, picture) = footage.read().expect("a picture").expect("not the end");
            assert_eq!((picture.width(), picture.height()), (160, 120));
            let seen = (at(&picture, 2, 5), at(&picture, 7, 5));
            assert!(seen.0 > 200 && seen.1 < 50, "{round} {index}: {seen:?}");
            assert!(last.is_none_or(|last| time > last), "{round} {index}");
            last = Some(time);
        }
        assert!(last.is_some_and(|last| last >= Duration::from_millis(800)));
        assert!(footage.read().expect("the end").is_none());
        footage.rewind().expect("the start");
    }
    drop(footage);
    // Of its own size nothing is scaled.
    let mut footage = Footage::file(&path, 1280).expect("an opened video");
    let (_, picture) = footage.read().expect("a picture").expect("not the end");
    assert_eq!((picture.width(), picture.height()), (320, 240));
    drop(footage);
    fs::remove_file(&path).expect("the test file");
    drop(session);
}

#[test]
fn a_video_of_a_turned_phone_stands_upright() {
    let Ok(session) = Session::start() else {
        return;
    };
    let path = file("turned.mp4");
    write_video(&path, 90).expect("a video");
    let mut footage = Footage::file(&path, 1280).expect("an opened video");
    let (_, picture) = footage.read().expect("a picture").expect("not the end");
    let seen = (at(&picture, 5, 2), at(&picture, 5, 7));
    assert_eq!((picture.width(), picture.height()), (240, 320));
    assert!(seen.0.abs_diff(seen.1) > 150, "{seen:?}");
    drop(footage);
    fs::remove_file(&path).expect("the test file");
    drop(session);
}

#[test]
fn what_is_no_video_or_no_webcam_is_refused() {
    if check().is_err() {
        return;
    }
    let path = file("text.mp4");
    fs::write(&path, "no video").expect("a test file");
    assert!(Footage::file(&path, 1280).is_err());
    fs::remove_file(&path).expect("the test file");
    assert!(Footage::file(&path, 1280).is_err());
    let webcams = webcams().expect("a list");
    assert!(webcams.iter().all(|webcam| !webcam.id.is_empty()));
    let missing = Footage::webcam("no such webcam", 1280).err();
    assert_eq!(missing.as_deref(), Some("the webcam is not connected"));
}
