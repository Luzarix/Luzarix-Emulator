// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Named pipes (Windows): one server per name, concurrent read and write, a clean end of a connection.
#![cfg(windows)]

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::pipe::{PipeListener, PipeStream, current_user_sid};

fn unique_name(tag: &str) -> String {
    let nanos = Instant::now().elapsed().as_nanos() ^ u128::from(std::process::id());
    format!(
        r"\\.\pipe\luz-platform-test-{tag}-{}-{nanos}",
        std::process::id()
    )
}

#[test]
fn the_user_has_a_sid() {
    let sid = current_user_sid().expect("sid");
    assert!(sid.starts_with("S-1-"), "{sid}");
}

#[test]
fn a_second_server_is_refused() {
    let name = unique_name("second");
    let _first = PipeListener::bind(&name).expect("first server");
    let second = PipeListener::bind(&name);
    assert_eq!(second.err().map(|e| e.kind()), Some(ErrorKind::AddrInUse));
}

#[test]
fn no_server_means_not_found() {
    let started = Instant::now();
    let result = PipeStream::connect(&unique_name("none"), Duration::from_millis(300));
    assert_eq!(result.err().map(|e| e.kind()), Some(ErrorKind::NotFound));
    assert!(started.elapsed() >= Duration::from_millis(250));
}

#[test]
fn clients_that_go_at_once_do_not_close_the_door() {
    let name = unique_name("gone");
    let mut listener = PipeListener::bind(&name).expect("server");
    let limit = Duration::from_secs(5);
    for _ in 0..3 {
        // Gone before the server looks: what a program does that only asks whether the pipe is there.
        drop(PipeStream::connect(&name, limit).expect("a passer-by"));
        let served = name.clone();
        let client = thread::spawn(move || {
            let (mut reader, _writer) = PipeStream::connect(&served, limit)?.split()?;
            let mut said = String::new();
            reader.read_to_string(&mut said).map(|_| said)
        });
        let (_reader, mut writer) = listener.accept().expect("accept").split().expect("split");
        writer.write_all(b"welcome").expect("write");
        drop((_reader, writer));
        assert_eq!(client.join().expect("client").expect("served"), "welcome");
    }
}

#[test]
fn writes_go_through_while_a_read_is_pending() {
    let name = unique_name("duplex");
    let mut listener = PipeListener::bind(&name).expect("server");
    let server = thread::spawn(move || {
        let (reader, mut writer) = listener.accept().expect("accept").split().expect("split");
        // An event goes out while the server's own read is still pending.
        let pending = thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(reader).read_line(&mut line).expect("read");
            line
        });
        thread::sleep(Duration::from_millis(100));
        writer.write_all(b"event\n").expect("write while reading");
        let request = pending.join().expect("reader");
        writer
            .write_all(format!("answer to {request}").as_bytes())
            .expect("answer");
    });
    let (reader, mut writer) = PipeStream::connect(&name, Duration::from_secs(5))
        .expect("connect")
        .split()
        .expect("split");
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    reader.read_line(&mut line).expect("event");
    assert_eq!(line, "event\n");
    writer.write_all(b"request\n").expect("request");
    line.clear();
    reader.read_line(&mut line).expect("answer");
    assert_eq!(line, "answer to request\n");
    server.join().expect("server");
}

#[test]
fn close_ends_a_pending_read() {
    let name = unique_name("close");
    let mut listener = PipeListener::bind(&name).expect("server");
    let client =
        thread::spawn(move || PipeStream::connect(&name, Duration::from_secs(5)).expect("connect"));
    let (mut reader, writer) = listener.accept().expect("accept").split().expect("split");
    let _client = client.join().expect("client");
    let pending = thread::spawn(move || {
        let mut buf = [0u8; 16];
        reader.read(&mut buf).expect("read ends cleanly")
    });
    thread::sleep(Duration::from_millis(100));
    writer.close();
    assert_eq!(pending.join().expect("reader"), 0);
}

/// `close` finds nothing to end when the reader is between two reads; the next one must not wait for ever.
#[test]
fn a_read_that_begins_after_close_ends_too() {
    let name = unique_name("late");
    let mut listener = PipeListener::bind(&name).expect("server");
    let client =
        thread::spawn(move || PipeStream::connect(&name, Duration::from_secs(5)).expect("connect"));
    let _server = listener.accept().expect("accept");
    let (mut reader, writer) = client.join().expect("client").split().expect("split");
    writer.close();
    let (sender, ended) = mpsc::channel();
    thread::spawn(move || sender.send(reader.read(&mut [0u8; 16]).expect("read ends cleanly")));
    assert_eq!(ended.recv_timeout(Duration::from_secs(5)), Ok(0));
}

#[test]
fn a_client_sees_the_end_when_the_server_goes() {
    let name = unique_name("gone");
    let mut listener = PipeListener::bind(&name).expect("server");
    let server = thread::spawn(move || {
        let stream = listener.accept().expect("accept");
        drop(stream);
    });
    let (mut reader, _writer) = PipeStream::connect(&name, Duration::from_secs(5))
        .expect("connect")
        .split()
        .expect("split");
    server.join().expect("server");
    let mut buf = [0u8; 16];
    assert_eq!(reader.read(&mut buf).expect("end of stream"), 0);
}
