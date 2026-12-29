// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! luzarix-agentd: the privileged agent of a Luzarix device (ADR 0003, protocol `luzarix-agent/1`).
//!
//! Listens on vsock port 9900, on 9901 for files the host sends (ADR 0032), each transfer in a session of its own, so
//! that a long installation holds nothing else up, and on 9902 for the host that waits for the next change (ADR 0035). It talks only to the host (peer CID 2).
//! A session proves it knows the per-instance key the host hands over on console port 13 (`/dev/hvc13`): the agent sends
//! a nonce, the host answers with HMAC-SHA256(key, nonce). Then JSON lines, `{"id", "method", "params"}` →
//! `{"id", "result"}` or `{"id", "error": {"kind", "message"}}`. The operations are a fixed list
//! (`ops`); nothing runs a command chosen by the host.

mod apps;
mod auth;
mod clock;
mod events;
mod file_put;
mod fingerprint;
mod google;
mod health;
mod ime;
mod key;
mod layers;
mod memory;
mod net;
mod netcond;
mod ops;
mod package;
mod package_install;
mod pm;
mod root;
mod setup;
mod setup_manifest;
mod setup_script;
mod staging;
mod trace;
mod trace_config;
mod ui;
mod vsock;
mod watchlist;

use std::io::{self, BufRead, BufReader, Read, Write};
use std::time::Duration;

use serde_json::{Value, json};

const PORT: u32 = 9900;
const TRANSFER_PORT: u32 = 9901;
const EVENTS_PORT: u32 = 9902;
const KEY_CONSOLE: &str = "/dev/hvc13";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const AUTH_LINE_LIMIT: u64 = 64 * 1024;
/// After the host proved the key: a part of a transfer is 256 KiB, a third longer in base64; a full clipboard takes up
/// to 1 MiB, more with escaped characters.
const LINE_LIMIT: u64 = 2 * 1024 * 1024;
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

fn log(message: &str) {
    eprintln!("luzarix-agentd: {message}");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("ui") {
        std::process::exit(ui::cli(&args[1..]));
    }
    if args.first().map(String::as_str) == Some("layers") {
        std::process::exit(layers::cli());
    }
    if args.first().map(String::as_str) == Some("apps") {
        std::process::exit(apps::cli());
    }
    if args.first().map(String::as_str) == Some("first-settings") {
        std::process::exit(watchlist::cli());
    }
    if args.first().map(String::as_str) == Some("root-off") {
        std::process::exit(root::cli());
    }
    health::start();
    memory::start();
    watchlist::start();
    ime::start();
    staging::start_reaper();
    setup::start();
    apps::start();
    let key = key::wait_for_key(KEY_CONSOLE);
    log("instance key received");
    for port in [TRANSFER_PORT, EVENTS_PORT] {
        let key = key.clone();
        std::thread::spawn(move || listen(port, &key));
    }
    listen(PORT, &key)
}

/// Serves the sessions on `port` one after the other; those of `TRANSFER_PORT` each at once, as an app can be installed
/// while a file is copied.
fn listen(port: u32, key: &[u8]) -> ! {
    let listener = loop {
        match vsock::Listener::bind(port) {
            Ok(listener) => break listener,
            Err(error) => {
                log(&format!("vsock port {port}: {error}"));
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    };
    log(&format!("listening on vsock port {port}"));
    loop {
        match listener.accept() {
            Ok((_, cid)) if cid != vsock::CID_HOST => log(&format!("refused a connection from cid {cid}")),
            Ok((stream, _)) if port == TRANSFER_PORT => {
                let key = key.to_vec();
                let begun = std::thread::Builder::new().spawn(move || session(stream, &key));
                if let Err(error) = begun {
                    log(&format!("no thread for a transfer: {error}"));
                }
            }
            Ok((stream, _)) => session(stream, key),
            Err(error) => {
                log(&format!("accept: {error}"));
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

fn session(stream: vsock::Stream, key: &[u8]) {
    match serve(stream, key) {
        Ok(()) => log("session closed"),
        Err(error) => log(&format!("session ended: {error}")),
    }
}

/// One message, one write: `writeln!` on the socket would send every formatting piece of the JSON as its
/// own vsock packet (thousands for a UI tree), more than the host's queue takes at once.
fn send(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    writer.write_all(&line)?;
    writer.flush()
}

/// Reads one line of at most `limit` bytes; `None` at the end of the stream.
fn read_line(reader: &mut impl BufRead, limit: u64) -> io::Result<Option<String>> {
    let mut line = String::new();
    let read = reader.by_ref().take(limit).read_line(&mut line)?;
    if read == 0 {
        return Ok(None);
    }
    if !line.ends_with('\n') {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
    }
    Ok(Some(line.trim_end().to_owned()))
}

fn serve(stream: vsock::Stream, key: &[u8]) -> io::Result<()> {
    let mut writer = stream.try_clone()?;
    stream.set_read_timeout(Some(AUTH_TIMEOUT))?;
    let reader_stream = stream.try_clone()?;
    let mut reader = BufReader::new(reader_stream);

    let nonce = auth::nonce()?;
    let hello = json!({"agent": "luzarix-agent", "protocol": 1, "version": VERSION, "events_port": EVENTS_PORT,
                       "nonce": auth::hex(&nonce)});
    send(&mut writer, &hello)?;
    let answer = read_line(&mut reader, AUTH_LINE_LIMIT)?.unwrap_or_default();
    let tag = serde_json::from_str::<Value>(&answer)
        .ok()
        .and_then(|value| value.get("auth").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default();
    if !auth::verify(key, &nonce, &tag) {
        send(&mut writer, &json!({"ok": false}))?;
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "authentication failed"));
    }
    send(&mut writer, &json!({"ok": true}))?;
    stream.set_read_timeout(None)?;
    log("host authenticated");

    while let Some(line) = read_line(&mut reader, LINE_LIMIT)? {
        send(&mut writer, &ops::handle(&line))?;
    }
    Ok(())
}
