// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The service over its pipes, muted: no test makes a noise or opens the microphone.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use luz_platform::pipe::PipeStream;

use super::*;
use crate::format::tests::header;

pub const WAIT: Duration = Duration::from_secs(5);

pub struct Bench {
    pub sound: Sound,
    pub pipe: String,
    folder: PathBuf,
    changes: Arc<AtomicUsize>,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

pub fn bench(name: &str) -> Bench {
    let id = format!("luz-sound-{name}-{}", std::process::id());
    let folder = std::env::temp_dir().join(&id);
    std::fs::create_dir_all(&folder).expect("the test folder");
    let muted = Volume {
        percent: 100,
        muted: true,
    };
    muted.store(&folder).expect("the volume");
    let pipe = format!(r"\\.\pipe\{id}");
    let changes = Arc::new(AtomicUsize::new(0));
    let counted = changes.clone();
    let changed = Arc::new(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
    });
    let sound = Sound::serve(&pipe, "Test", &folder, Arc::new(|_| {}), changed).expect("serves");
    Bench {
        sound,
        pipe,
        folder,
        changes,
    }
}

pub fn until(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn what_android_plays_is_seen_and_ends() {
    let bench = bench("plays");
    let status = bench.sound.status();
    assert!(status.volume.muted && !status.playing && status.input == Input::Silence);
    let (_reader, mut writer) = PipeStream::connect(&bench.pipe, WAIT)
        .and_then(PipeStream::split)
        .expect("connects");
    let mut packet = header(1, 2, 48_000, 1920).to_vec();
    packet.extend([0; 1920]);
    writer.write_all(&packet).expect("writes");
    until("it plays", || bench.sound.status().playing);
    until("it ended", || !bench.sound.status().playing);
    assert_eq!(bench.changes.load(Ordering::SeqCst), 2);
}

#[test]
fn an_app_records_the_chosen_file_and_then_silence() {
    let bench = bench("records");
    let path = bench.folder.join("voice.wav");
    std::fs::write(&path, wav::tests::file(8_000, &[16_384; 4_000])).expect("a file");
    let missing = Input::File {
        path: bench.folder.join("none.wav"),
        repeat: false,
    };
    assert!(bench.sound.set_input(missing).is_err());
    let (mut reader, mut writer) = PipeStream::connect(&format!("{}-in", bench.pipe), WAIT)
        .and_then(PipeStream::split)
        .expect("connects");
    writer
        .write_all(&header(1, 1, 16_000, 0))
        .expect("the format");
    let mut second = vec![1u8; 3_200];
    reader.read_exact(&mut second).expect("silence");
    assert!(second.iter().all(|byte| *byte == 0));
    assert!(bench.sound.status().recording);
    let voice = Input::File {
        path,
        repeat: false,
    };
    bench.sound.set_input(voice.clone()).expect("a WAV file");
    assert_eq!(bench.sound.status().input, voice);
    // Whatever waited in the pipe is silence; then half a second of the file, then silence again.
    let end = Instant::now() + 2 * WAIT;
    let mut heard = Vec::new();
    while heard.last() != Some(&0) {
        assert!(Instant::now() < end, "{heard:?}");
        reader.read_exact(&mut second).expect("sound");
        let samples = second.as_chunks::<2>().0.iter();
        let loud = samples.filter(|sample| sample[1] == 0x3f).count();
        if loud > 0 || !heard.is_empty() {
            heard.push(loud);
        }
    }
    let total: usize = heard.iter().sum();
    assert!((7_990..=8_000).contains(&total), "{heard:?}");
    drop((reader, writer));
    until("the recording ended", || !bench.sound.status().recording);
}

#[test]
fn a_changed_volume_is_told_and_kept() {
    let bench = bench("volume");
    let quiet = Volume {
        percent: 30,
        muted: false,
    };
    bench.sound.set_volume(quiet);
    bench.sound.set_volume(quiet);
    assert_eq!(bench.changes.load(Ordering::SeqCst), 1);
    assert_eq!(Volume::load(&bench.folder), quiet);
}
