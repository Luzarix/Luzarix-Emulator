// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use std::io::Read;
use std::sync::mpsc;

use luz_platform::pipe::PipeListener;

use super::*;

/// A guest that echoes `lines` empty lines on `pipe`, then takes what comes and says nothing.
fn guest(pipe: &str, lines: usize) -> thread::JoinHandle<()> {
    let mut listener = PipeListener::bind(pipe).unwrap();
    thread::spawn(move || {
        let (mut reader, mut writer) = listener.accept().unwrap().split().unwrap();
        let mut byte = [0u8; 1];
        let mut echoed = 0;
        while reader.read(&mut byte).is_ok_and(|n| n == 1) {
            if echoed < lines {
                writer.write_all(b"\r\nconsole:/ $ ").unwrap();
                echoed += 1;
            }
        }
    })
}

#[test]
fn a_guest_that_stands_still_does_not_answer_an_empty_line() {
    let name = format!("luz-console-{}", std::process::id());
    let pipe = format!(r"\\.\pipe\{name}");
    let guest = guest(&pipe, 2);
    let log = std::env::temp_dir().join(format!("{name}.log"));
    let (sender, output) = mpsc::channel();
    let console = Console::start(
        pipe,
        log.clone(),
        Some(Box::new(move |data: &[u8]| {
            let _ = sender.send(data.to_vec());
        })),
    );
    let long = Duration::from_secs(20);
    let begun = Instant::now();
    while !console.answers(long) {
        // Not connected yet: that answers at once.
        assert!(begun.elapsed() < long);
        thread::sleep(Duration::from_millis(10));
    }
    assert!(output.recv_timeout(long).unwrap().starts_with(b"\r\n"));
    assert!(console.answers(long));
    assert!(!console.answers(Duration::from_millis(200)));
    // What comes after the time counts for the next question.
    *lock(&console.heard) += 1;
    assert!(console.answers(Duration::ZERO));
    assert!(!console.answers(Duration::from_millis(200)));
    *lock(&console.writer) = None;
    console.finish(Instant::now() + Duration::from_secs(5));
    drop(guest);
    let _ = std::fs::remove_file(log);
}
