// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The device's own network stack (ADR 0024): `luz-net` next to crosvm in the runtime pack.
//!
//! crosvm's slirp process relays the device's frames to `luz-net`'s pipe (crosvm patch 0014, `LUZ_NET_PIPE` in
//! crosvm's environment). `luz-net` answers DHCP, ARP and DNS and opens every TCP connection and UDP flow again
//! on the host — directly, or through the device's upstream proxy with nothing sent around it. It is controlled
//! over its stdin / stdout (one JSON object per line) and ends when its stdin closes, so it never outlives the
//! runtime. Without `luz-net` in the pack the device keeps libslirp.

use std::fmt;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_agent::Log;
use luz_platform::log_file::{LOG_BOUND, turn_if_over};
use serde_json::{Map, Value, json};

pub use crate::proxy::{ProxyError, proxy_url, redacted};

pub const EXE: &str = "luz-net.exe";
const READY_TIMEOUT: Duration = Duration::from_secs(30);
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// `luz-net` of the runtime pack next to `crosvm`, or `None` (the device keeps libslirp).
pub fn available(crosvm: &Path) -> Option<PathBuf> {
    let exe = crosvm.parent()?.join(EXE);
    exe.is_file().then_some(exe)
}

/// Why `luz-net` did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    /// It did not start: the message names its log file.
    Start(String),
    /// It is not running (stopped, or it ended).
    NotRunning,
    /// No answer in 10 s.
    NoAnswer,
    /// It refused the request (a bad proxy URL): its error.
    Refused(String),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start(message) | Self::Refused(message) => f.write_str(message),
            Self::NotRunning => f.write_str("luz-net is not running"),
            Self::NoAnswer => f.write_str("luz-net did not answer"),
        }
    }
}

impl std::error::Error for NetError {}

struct Running {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<Map<String, Value>>,
    next_id: u64,
}

/// One `luz-net` process for one device.
pub struct NetStack {
    exe: PathBuf,
    pipe: String,
    proxy: Mutex<String>,
    log_file: PathBuf,
    log: Log,
    running: Mutex<Option<Running>>,
}

impl NetStack {
    pub fn new(exe: PathBuf, pipe: String, proxy: String, log_file: PathBuf, log: Log) -> NetStack {
        NetStack {
            exe,
            pipe,
            proxy: Mutex::new(proxy),
            log_file,
            log,
            running: Mutex::new(None),
        }
    }

    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The upstream proxy URL now (`""`: direct).
    pub fn proxy(&self) -> String {
        self.proxy
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// `luz-net` for this device. The proxy itself comes over stdin: every program of the user can read a
    /// command line, and the proxy has a password.
    fn command(&self, proxy: &str) -> Command {
        let mut command = Command::new(&self.exe);
        command.arg("--pipe").arg(&self.pipe);
        if !proxy.is_empty() {
            command.args(["--proxy", "-"]);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
        command
    }

    fn spawn(&self, proxy: &str) -> Option<Running> {
        // luz-net writes its log itself: it is bounded between its runs.
        turn_if_over(&self.log_file, LOG_BOUND);
        let log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_file)
            .ok()?;
        let mut child = self.command(proxy).stderr(log).spawn().ok()?;
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        };
        if !proxy.is_empty() && writeln!(stdin, "{proxy}").is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        let (sender, lines) = mpsc::channel();
        let reader = thread::Builder::new()
            .name("luz-net-out".to_string())
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { return };
                    if let Ok(Value::Object(message)) = serde_json::from_str(&line)
                        && sender.send(message).is_err()
                    {
                        return;
                    }
                }
            });
        if reader.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        Some(Running {
            child,
            stdin,
            lines,
            next_id: 1,
        })
    }

    /// Starts `luz-net` and waits for its `ready`.
    pub fn start(&self) -> Result<(), NetError> {
        let proxy = self.proxy();
        let mut running = self.spawn(&proxy);
        let ready = running
            .as_ref()
            .and_then(|run| run.lines.recv_timeout(READY_TIMEOUT).ok());
        if ready.as_ref().and_then(|message| message.get("event")) != Some(&json!("ready")) {
            if let Some(run) = running.take() {
                end(run);
            }
            let name = self
                .log_file
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            return Err(NetError::Start(format!(
                "luz-net did not start (see {name})"
            )));
        }
        *self.running() = running;
        let upstream = if proxy.is_empty() {
            "direct".to_string()
        } else {
            redacted(&proxy)
        };
        (self.log)(&format!(
            "network: own stack on {}, upstream {upstream}",
            self.pipe
        ));
        Ok(())
    }

    /// One request; `params: None` sends none.
    pub fn call(&self, method: &str, params: Option<Value>) -> Result<Value, NetError> {
        let mut slot = self.running();
        let run = slot.as_mut().ok_or(NetError::NotRunning)?;
        if !matches!(run.child.try_wait(), Ok(None)) {
            return Err(NetError::NotRunning);
        }
        let id = run.next_id;
        run.next_id += 1;
        let mut message = json!({ "id": id, "method": method });
        if let Some(params) = params {
            message["params"] = params;
        }
        if writeln!(run.stdin, "{message}")
            .and_then(|()| run.stdin.flush())
            .is_err()
        {
            return Err(NetError::NotRunning);
        }
        let answer = loop {
            let answer = run
                .lines
                .recv_timeout(CALL_TIMEOUT)
                .map_err(|_| NetError::NoAnswer)?;
            if answer.get("id").and_then(Value::as_u64) == Some(id) {
                break answer;
            }
        };
        if let Some(error) = answer.get("error") {
            let text = error
                .as_str()
                .map_or_else(|| error.to_string(), str::to_string);
            return Err(NetError::Refused(text));
        }
        Ok(answer.get("result").cloned().unwrap_or(Value::Null))
    }

    /// Changes the upstream (`""`: direct); returns what `luz-net` reports (`direct` or the URL without
    /// credentials).
    pub fn set_proxy(&self, url: &str) -> Result<String, NetError> {
        let result = self.call("proxy", Some(json!({ "url": url })))?;
        *self.proxy.lock().unwrap_or_else(PoisonError::into_inner) = url.to_string();
        let upstream = if url.is_empty() {
            "direct".to_string()
        } else {
            redacted(url)
        };
        (self.log)(&format!("network: upstream {upstream}"));
        Ok(result
            .get("upstream")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string())
    }

    /// The process id of `luz-net` while it runs.
    pub fn pid(&self) -> Option<u32> {
        self.running().as_ref().map(|run| run.child.id())
    }

    /// LVMP `net.stats`.
    pub fn stats(&self) -> Result<Value, NetError> {
        self.call("stats", None)
    }

    /// Ends `luz-net`: its stdin closes, then it is killed after 5 s.
    pub fn stop(&self) {
        if let Some(run) = self.running().take() {
            end(run);
        }
    }
}

impl Drop for NetStack {
    fn drop(&mut self) {
        self.stop();
    }
}

fn end(run: Running) {
    let Running {
        mut child, stdin, ..
    } = run;
    drop(stdin); // luz-net ends with its stdin
    let deadline = Instant::now() + STOP_TIMEOUT;
    while Instant::now() < deadline {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
#[path = "netstack_tests.rs"]
mod tests;
