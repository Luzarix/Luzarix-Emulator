// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Text in any language: `input.text` hands Unicode text to the board's input method `luzarix-ime`
//! (`rom/packages/luzarix-ime`), which commits it into the focused field; `ime.setup` makes it the device's input
//! method.
//!
//! The input method connects to the abstract socket `@luzarix-ime` of the agent. Only a peer whose uid is the
//! package's own (`/data/system/packages.list`) is taken: any other app would read what the user types. The agent
//! sends `{"id", "text"}` or `{"id", "method", …}` lines (the clipboard); the input method answers `{"id", "ok": true}`
//! or `{"id", "error"}` (`no_field`: no text field has the focus), and reports by itself what `events.rs` keeps.

use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::events::EVENTS;
use crate::ops::{Outcome, run};

pub const PACKAGE: &str = "com.luzarix.ime";
pub const COMPONENT: &str = "com.luzarix.ime/.LuzarixIme";
const SOCKET: &[u8] = b"luzarix-ime";
const PACKAGES_LIST: &str = "/data/system/packages.list";
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
const TEXT_LIMIT: usize = 65536;
/// Characters. Android passes the clipboard between processes in one message of at most 1 MiB, two bytes a character.
const CLIPBOARD_LIMIT: usize = 256 * 1024;
const RETRY: Duration = Duration::from_secs(2);

struct Link {
    stream: UnixStream,
    answers: Receiver<Value>,
    next_id: u64,
}

static LINK: Mutex<Option<Link>> = Mutex::new(None);

/// Accepts the input method's connections for the life of the agent; the newest one is used.
pub fn start() {
    thread::spawn(|| {
        loop {
            match SocketAddr::from_abstract_name(SOCKET).and_then(|address| UnixListener::bind_addr(&address)) {
                Ok(listener) => serve(&listener),
                Err(error) => eprintln!("luzarix-agentd: @luzarix-ime: {error}"),
            }
            thread::sleep(RETRY);
        }
    });
}

fn serve(listener: &UnixListener) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { return };
        let (peer, expected) = (peer_uid(&stream), package_uid(PACKAGE));
        if peer.is_none() || peer != expected {
            eprintln!("luzarix-agentd: @luzarix-ime: refused uid {peer:?} (the input method is {expected:?})");
            continue;
        }
        let Ok(reader) = stream.try_clone().map(BufReader::new) else { continue };
        let (sender, answers) = mpsc::channel();
        if let Ok(mut link) = LINK.lock() {
            *link = Some(Link { stream, answers, next_id: 1 });
        }
        thread::spawn(move || read(reader, &sender));
    }
}

/// The input method's lines until it goes: events are kept, answers go to who asked.
fn read(reader: impl BufRead, answers: &Sender<Value>) {
    for line in reader.lines() {
        let Ok(line) = line else { return };
        let Ok(value) = serde_json::from_str::<Value>(&line) else { continue };
        if value.get("event").is_some() {
            EVENTS.note(&value);
        } else if answers.send(value).is_err() {
            return;
        }
    }
}

/// The uid of the process at the other end (`SO_PEERCRED`).
fn peer_uid(stream: &UnixStream) -> Option<u32> {
    let mut credentials = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `credentials` and `size` are valid for the call and sized for SO_PEERCRED.
    let result = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED,
                         (&mut credentials as *mut libc::ucred).cast(), &mut size)
    };
    (result == 0).then_some(credentials.uid)
}

/// `<package> <uid> …` lines of `packages.list`.
pub fn package_uid_in(list: &str, package: &str) -> Option<u32> {
    list.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        (fields.next()? == package).then(|| fields.next()?.parse().ok()).flatten()
    })
}

fn package_uid(package: &str) -> Option<u32> {
    package_uid_in(&std::fs::read_to_string(PACKAGES_LIST).ok()?, package)
}

/// `input.text {text}`.
pub fn text(params: &Value) -> Outcome {
    let text = params.get("text").and_then(Value::as_str).unwrap_or_default();
    if text.is_empty() || text.len() > TEXT_LIMIT * 4 || text.chars().count() > TEXT_LIMIT {
        return Err(("invalid_params", format!("text of 1-{TEXT_LIMIT} characters")));
    }
    ask(json!({"text": text})).map(|_| json!({}))
}

/// `clipboard.get` → `{text}`: empty without a text on it.
pub fn clipboard() -> Outcome {
    let answer = ask(json!({"method": "clipboard.get"}))?;
    Ok(json!({"text": answer.get("text").and_then(Value::as_str).unwrap_or_default()}))
}

/// `clipboard.set {text}`.
pub fn set_clipboard(params: &Value) -> Outcome {
    let text = crate::ops::text(params, "text")?;
    if text.chars().count() > CLIPBOARD_LIMIT {
        return Err(("invalid_params", format!("the clipboard takes at most {CLIPBOARD_LIMIT} characters")));
    }
    ask(json!({"method": "clipboard.set", "text": text})).map(|_| json!({}))
}

/// One request to the input method and its answer.
fn ask(request: Value) -> Outcome {
    let mut guard = LINK.lock().map_err(|_| ("internal_error", "input method link poisoned".to_owned()))?;
    let Some(link) = guard.as_mut() else {
        return Err(("unavailable", "the device's input method is not ready: unlock the screen, or wait until the device has started".to_owned()));
    };
    match exchange(link, request) {
        Ok(answer) if answer.get("ok").and_then(Value::as_bool) == Some(true) => Ok(answer),
        Ok(answer) => Err(match answer.get("error").and_then(Value::as_str).unwrap_or("internal_error") {
            "no_field" => ("vm_state", "no text field has the focus".to_owned()),
            error => ("internal_error", error.to_owned()),
        }),
        Err(error) => {
            *guard = None;
            Err(("unavailable", format!("the input method went away: {error}")))
        }
    }
}

fn exchange(link: &mut Link, mut request: Value) -> std::io::Result<Value> {
    let id = link.next_id;
    link.next_id += 1;
    request["id"] = json!(id);
    let mut line = serde_json::to_vec(&request)?;
    line.push(b'\n');
    link.stream.write_all(&line)?;
    loop {
        let answer = link.answers.recv_timeout(ANSWER_TIMEOUT).map_err(|error| match error {
            RecvTimeoutError::Timeout => std::io::ErrorKind::TimedOut,
            RecvTimeoutError::Disconnected => std::io::ErrorKind::UnexpectedEof,
        })?;
        if answer.get("id").and_then(Value::as_u64) == Some(id) {
            return Ok(answer);
        }
    }
}

/// `ime.setup`: the board's input method enabled and selected when the image has it; `{ime}` names it, null when
/// the image has none.
pub fn setup() -> Outcome {
    if package_uid(PACKAGE).is_none() {
        return Ok(json!({"ime": null}));
    }
    run("/system/bin/cmd", &["input_method", "ime", "enable", COMPONENT])?;
    run("/system/bin/cmd", &["input_method", "ime", "set", COMPONENT])?;
    Ok(json!({"ime": COMPONENT}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_uid_comes_from_packages_list() {
        let list = "com.android.shell 2000 0 /data/user_de/0/com.android.shell platform:privapp 3002,3003 0 37 0\n\
                    com.luzarix.ime 10187 0 /data/user/0/com.luzarix.ime default:privapp 3003 0 37 0\n";
        assert_eq!(package_uid_in(list, "com.luzarix.ime"), Some(10187));
        assert_eq!(package_uid_in(list, "com.luzarix"), None);
    }

    #[test]
    fn answers_and_events_come_on_one_connection() {
        let (stream, mut method) = UnixStream::pair().unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        let (sender, answers) = mpsc::channel();
        thread::spawn(move || read(reader, &sender));
        let mut link = Link { stream, answers, next_id: 7 };
        let other = thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(method.try_clone().unwrap()).read_line(&mut line).unwrap();
            method.write_all(b"{\"event\":\"rain\",\"value\":1}\nnonsense\n{\"id\":6,\"ok\":true}\n").unwrap();
            method.write_all(b"{\"id\":7,\"ok\":true,\"text\":\"hi\"}\n").unwrap();
            line
        });
        let answer = exchange(&mut link, json!({"method": "clipboard.get"})).unwrap();
        assert_eq!(answer["text"], "hi");
        let asked: Value = serde_json::from_str(&other.join().unwrap()).unwrap();
        assert_eq!(asked, json!({"id": 7, "method": "clipboard.get"}));
        assert!(exchange(&mut link, json!({"text": "x"})).is_err(), "the input method went away");
    }

    #[test]
    fn text_is_checked_before_anything_is_sent() {
        assert_eq!(text(&json!({"text": ""})).unwrap_err().0, "invalid_params");
        assert_eq!(text(&json!({})).unwrap_err().0, "invalid_params");
    }
}
