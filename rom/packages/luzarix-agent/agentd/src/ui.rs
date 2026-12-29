// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The UI tree of the screen: the client of `luzarix-ui` (`rom/packages/luzarix-ui`), a Java server that
//! keeps one UiAutomation connection and answers on the abstract socket `@luzarix-ui` with the XML of
//! `uiautomator dump`, in milliseconds instead of seconds. The server is started on the first request
//! (`app_process`, its own session) and leaves by itself when nothing asks for a minute.
//!
//! Used by the `ui.tree` operation (host over vsock) and by `luzarix-agentd ui dump` (adb shell).

use std::io::{self, Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::ops::Outcome;

const SOCKET: &[u8] = b"luzarix-ui";
pub const JAR: &str = "/product/framework/luzarix-ui.jar";
const START_TIMEOUT: Duration = Duration::from_secs(10);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);
const ANSWER_LIMIT: u64 = 32 << 20;
const IDLE_LIMIT_MS: u64 = 5_000;

/// What the server answered.
#[derive(Debug, PartialEq)]
pub struct Answer {
    pub generation: u64,
    pub changed: bool,
    pub ms: u64,
    pub xml: String,
}

/// A request line from the operation's params: `dump [windows] [since=<n>] [idle=<ms>]`.
pub fn request_line(params: &Value) -> Result<String, (&'static str, String)> {
    let mut line = String::from("dump");
    if params.get("all").and_then(Value::as_bool).unwrap_or(false) {
        line.push_str(" all");
    } else if params.get("windows").and_then(Value::as_bool).unwrap_or(false) {
        line.push_str(" windows");
    }
    if let Some(since) = params.get("since").filter(|v| !v.is_null()) {
        let since = since.as_u64().ok_or(("invalid_params", "since must be a generation number".to_owned()))?;
        line.push_str(&format!(" since={since}"));
    }
    if let Some(idle) = params.get("idle_ms").filter(|v| !v.is_null()) {
        let idle = idle.as_u64().filter(|ms| *ms <= IDLE_LIMIT_MS)
            .ok_or(("invalid_params", format!("idle_ms must be 0-{IDLE_LIMIT_MS}")))?;
        line.push_str(&format!(" idle={idle}"));
    }
    Ok(line)
}

/// `ui.tree`: the XML of the active window (or of every window), unless it did not change since `since`.
pub fn tree(params: &Value) -> Outcome {
    let answer = ask(&request_line(params)?, JAR)?;
    Ok(json!({"generation": answer.generation, "changed": answer.changed, "ms": answer.ms, "xml": answer.xml}))
}

/// Sends one request, starting the server when it is not there.
pub fn ask(line: &str, jar: &str) -> Result<Answer, (&'static str, String)> {
    let mut stream = match connect() {
        Ok(stream) => stream,
        Err(_) => start_and_connect(jar).map_err(|e| ("unavailable", format!("luzarix-ui did not start: {e}")))?,
    };
    let data = exchange(&mut stream, line).map_err(|e| ("internal_error", format!("luzarix-ui: {e}")))?;
    parse(&data)
}

fn connect() -> io::Result<UnixStream> {
    UnixStream::connect_addr(&SocketAddr::from_abstract_name(SOCKET)?)
}

fn start_and_connect(jar: &str) -> io::Result<UnixStream> {
    let mut command = Command::new("/system/bin/app_process");
    command.env("CLASSPATH", jar).args(["/system/bin", "luzarix.ui.UiServer"])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Its own session: the end of an adb shell (SIGHUP) or of the agent's session does not take it along.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    // Reaped when it leaves (idle), so a long-lived agent keeps no zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    let started = Instant::now();
    loop {
        match connect() {
            Ok(stream) => return Ok(stream),
            Err(error) if started.elapsed() > START_TIMEOUT => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn exchange(stream: &mut UnixStream, line: &str) -> io::Result<Vec<u8>> {
    stream.set_read_timeout(Some(ANSWER_TIMEOUT))?;
    stream.write_all(format!("{line}\n").as_bytes())?;
    let mut data = Vec::new();
    stream.take(ANSWER_LIMIT).read_to_end(&mut data)?;
    Ok(data)
}

/// `OK gen=<n> ms=<t> bytes=<b>\n<xml>`, `UNCHANGED gen=<n>\n` or `ERR <message>\n`.
pub fn parse(data: &[u8]) -> Result<Answer, (&'static str, String)> {
    let split = data.iter().position(|&b| b == b'\n').unwrap_or(data.len());
    let header = String::from_utf8_lossy(&data[..split]).into_owned();
    let body = data.get(split + 1..).unwrap_or_default();
    let field = |name: &str| -> u64 {
        header.split_whitespace().find_map(|word| word.strip_prefix(name)).and_then(|v| v.parse().ok()).unwrap_or(0)
    };
    if let Some(message) = header.strip_prefix("ERR ") {
        return Err(("internal_error", format!("luzarix-ui: {message}")));
    }
    if header.starts_with("UNCHANGED") {
        return Ok(Answer { generation: field("gen="), changed: false, ms: 0, xml: String::new() });
    }
    if !header.starts_with("OK") {
        return Err(("internal_error", format!("luzarix-ui answered {header:?}")));
    }
    let expected = field("bytes=") as usize;
    if body.len() != expected {
        return Err(("internal_error", format!("luzarix-ui sent {} of {expected} bytes", body.len())));
    }
    Ok(Answer { generation: field("gen="), changed: true, ms: field("ms="), xml: String::from_utf8_lossy(body).into_owned() })
}

/// `luzarix-agentd ui dump [--windows | --all] [--idle <ms>] [--since <generation>]` / `ui ping`: for adb shell; the XML on stdout.
pub fn cli(args: &[String]) -> i32 {
    let jar = std::env::var("LUZARIX_UI_JAR").unwrap_or_else(|_| JAR.to_owned());
    let mut params = json!({});
    let mut words = args.iter();
    let command = words.next().map(String::as_str).unwrap_or("dump");
    while let Some(word) = words.next() {
        match word.as_str() {
            "--windows" => params["windows"] = json!(true),
            "--all" => params["all"] = json!(true),
            "--idle" => params["idle_ms"] = json!(words.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)),
            "--since" => params["since"] = json!(words.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)),
            other => {
                eprintln!("luzarix-agentd ui: unknown option {other}");
                return 2;
            }
        }
    }
    let line = match command {
        "dump" => request_line(&params),
        "ping" => Ok("ping".to_owned()),
        other => Err(("invalid_params", format!("unknown command {other} (dump, ping)"))),
    };
    match line.and_then(|line| ask(&line, &jar)) {
        Ok(answer) => {
            let mut out = io::stdout().lock();
            let _ = out.write_all(answer.xml.as_bytes());
            if command == "ping" {
                let _ = writeln!(out, "luzarix-ui gen={}", answer.generation);
            }
            0
        }
        Err((_, message)) => {
            eprintln!("{message}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_lines_from_params() {
        assert_eq!(request_line(&json!({})).unwrap(), "dump");
        assert_eq!(request_line(&json!({"windows": true, "since": 7, "idle_ms": 300})).unwrap(),
                   "dump windows since=7 idle=300");
        assert_eq!(request_line(&json!({"all": true, "windows": true})).unwrap(), "dump all");
        assert!(request_line(&json!({"idle_ms": 60000})).is_err());
        assert!(request_line(&json!({"since": "x"})).is_err());
    }

    #[test]
    fn answers_are_parsed() {
        let xml = "<?xml version='1.0' ?><hierarchy rotation=\"0\"/>";
        let ok = format!("OK gen=12 ms=31 bytes={}\n{xml}", xml.len());
        assert_eq!(parse(ok.as_bytes()).unwrap(), Answer { generation: 12, changed: true, ms: 31, xml: xml.to_owned() });
        assert!(!parse(b"UNCHANGED gen=12\n").unwrap().changed);
        assert!(parse(b"ERR uid 10050 may not ask\n").is_err());
        assert!(parse(b"OK gen=1 ms=1 bytes=99\n<short/>").is_err());
    }
}
