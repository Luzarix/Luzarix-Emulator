// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The service against a device's cameras played by the test, over a real pipe. No webcam is turned on.

use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use luz_platform::pipe::{PipeListener, PipeReader, PipeWriter};

use super::*;
use files::{bitmap, film};

#[path = "test_files.rs"]
mod files;

const BACK: u32 = 0;
const FRONT: u32 = 1;

/// The device's end of the connection.
struct Device {
    cameras: Cameras,
    reader: PipeReader,
    writer: PipeWriter,
    turns: Arc<AtomicU8>,
    heard: Receiver<Status>,
    _listener: PipeListener,
}

impl Device {
    fn connected(name: &str) -> Device {
        let pipe = format!(r"\\.\pipe\luz-camera-{}-{name}", std::process::id());
        let mut listener = PipeListener::bind(&pipe).expect("a pipe");
        let turns = Arc::new(AtomicU8::new(0));
        let (tell, heard) = channel();
        let turned = turns.clone();
        let cameras = Cameras::start(
            &pipe,
            Arc::new(move || turned.load(Ordering::Relaxed)),
            Arc::new(|_| {}),
            Arc::new(move |status| {
                let _ = tell.send(status);
            }),
        );
        let (reader, writer) = listener
            .accept()
            .and_then(|stream| stream.split())
            .expect("a connection");
        let mut device = Device {
            cameras: cameras.expect("a thread"),
            reader,
            writer,
            turns,
            heard,
            _listener: listener,
        };
        assert!(!device.cameras.status().ready);
        device.tell(1, 1);
        device.wait(|status| status.ready);
        device
    }

    fn tell(&mut self, told: u32, value: u32) {
        let message = [told.to_le_bytes(), value.to_le_bytes()].concat();
        self.writer.write_all(&message).expect("a message");
    }

    /// The camera, the size and the brightness in the middle of the next picture.
    fn picture(&mut self) -> (u32, u32, u32, u8) {
        let mut header = [0; 16];
        self.reader.read_exact(&mut header).expect("a header");
        let number = |at: usize| {
            let bytes = header[at * 4..at * 4 + 4].try_into();
            u32::from_le_bytes(bytes.expect("four bytes"))
        };
        assert_eq!(&header[..4], b"LCAM");
        let (camera, width, height) = (number(1), number(2), number(3));
        let mut bytes = vec![0; (width * height * 3 / 2) as usize];
        self.reader.read_exact(&mut bytes).expect("a picture");
        let middle = (width * (height / 2) + width / 2) as usize;
        let bright = bytes.get(middle).copied().unwrap_or(0);
        (camera, width, height, bright)
    }

    fn wait(&self, wanted: impl Fn(&Status) -> bool) -> Status {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let status = self.heard.recv_timeout(left).expect("another status");
            if wanted(&status) {
                return status;
            }
        }
    }
}

fn file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("luz-camera-{}-{name}", std::process::id()))
}

#[test]
fn a_still_picture_is_sent_once_for_each_camera_and_turn() {
    let mut device = Device::connected("still");
    device.tell(2, BACK);
    assert_eq!(device.picture(), (BACK, 0, 0, 0), "its own test picture");
    let status = device.wait(|status| status.back);
    assert!(!status.front && device.cameras.in_use());

    let path = file("still.bmp");
    fs::write(&path, bitmap(80, 40, 255)).expect("a test file");
    let source = Source::Image(path.clone());
    device
        .cameras
        .set_source(source.clone())
        .expect("a picture");
    // All of it in the sensor's frame of 3:4, on its side.
    assert_eq!(device.picture(), (BACK, 106, 80, 255));
    device.wait(|status| status.source == source);
    device.tell(4, BACK);
    device.tell(2, FRONT);
    assert_eq!(
        device.picture(),
        (FRONT, 106, 80, 255),
        "not the back one again"
    );
    device.turns.store(1, Ordering::Relaxed);
    assert_eq!(device.picture(), (BACK, 80, 60, 255));
    device.tell(4, FRONT);
    assert_eq!(device.picture(), (FRONT, 80, 60, 255));
    device.tell(4, BACK);
    device
        .cameras
        .set_source(Source::TestPicture)
        .expect("a source");
    assert_eq!(device.picture(), (BACK, 0, 0, 0));

    fs::write(&path, "no picture").expect("a test file");
    assert!(device.cameras.set_source(source).is_err());
    assert_eq!(device.cameras.status().source, Source::TestPicture);
    fs::remove_file(&path).expect("the test file");
    device.tell(3, BACK);
    device.tell(3, FRONT);
    device.wait(|status| !status.back && !status.front);
}

#[test]
fn a_video_plays_while_a_camera_is_in_use() {
    let path = file("film.avi");
    fs::write(&path, film(&[60, 120, 180, 240], 10)).expect("a test file");
    let mut device = Device::connected("film");
    let source = |repeat| Source::Video {
        path: path.clone(),
        repeat,
    };
    device.cameras.set_source(source(true)).expect("a video");
    assert!(!device.cameras.shared.lock().filming, "nobody looks");
    device.tell(2, BACK);
    let started = Instant::now();
    let mut seen = Vec::new();
    while seen.len() < 9 {
        let (_, _, _, bright) = device.picture();
        seen.push(bright);
        device.tell(4, BACK);
    }
    // Black until the first one, then the four of them over and over at their own speed.
    let first = seen
        .iter()
        .position(|&bright| bright > 40)
        .expect("a picture");
    let round = &seen[first..first + 5];
    assert!(round[..4].is_sorted() && round[4] == round[0], "{seen:?}");
    assert!(started.elapsed() > Duration::from_millis(500));

    device.cameras.set_source(source(false)).expect("a video");
    let brightest = round[3];
    while device.picture().3 != brightest {
        device.tell(4, BACK);
    }
    device.tell(4, BACK);
    device.tell(3, BACK);
    device.wait(|status| !status.back);
    let end = Instant::now() + Duration::from_secs(10);
    while device.cameras.shared.lock().filming {
        assert!(Instant::now() < end, "the video is left open");
        std::thread::sleep(Duration::from_millis(50));
    }
    fs::write(&path, "no video").expect("a file nobody holds");
    assert!(device.cameras.set_source(source(true)).is_err());
    fs::remove_file(&path).expect("the test file");
}

#[test]
fn a_webcam_that_is_gone_is_a_problem_the_user_hears_of() {
    let mut device = Device::connected("webcam");
    let webcam = Source::Webcam(Webcam {
        id: "gone".into(),
        name: "Gone".into(),
    });
    device.cameras.set_source(webcam.clone()).expect("a choice");
    assert_eq!(device.cameras.status().problem, None, "not tried yet");
    device.tell(2, FRONT);
    let status = device.wait(|status| status.problem.is_some());
    assert_eq!((status.source, status.front), (webcam, true));
    let (camera, width, _, bright) = device.picture();
    assert_eq!((camera, bright), (FRONT, 0), "black");
    assert!(width > 0);
    device
        .cameras
        .set_source(Source::TestPicture)
        .expect("a source");
    assert_eq!(device.cameras.status().problem, None);
}
