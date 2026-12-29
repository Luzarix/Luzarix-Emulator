// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luz-net check` of the runtime pack (ADR 0049): whether a device would reach the internet through a proxy. One process
//! for a check; the proxy with its password goes in on the standard input, one line of JSON comes out.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use luz_api::types::proxies::{ExitLocation, ExitSystem, ProxyCheck};
use luz_library::ids::now_ms;
use serde::{Deserialize, Serialize};

use crate::spec::NETSTACK_EXE;

/// `luz-net` ends a check after 20 s by itself; the rest is for its start on a busy computer.
const LIMIT: Duration = Duration::from_secs(40);
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// A `luz-net` from before there was a check ends at once with this.
const WITHOUT_CHECK: &str = "--pipe is required";
/// No answer is longer.
const MAX_ANSWER: u64 = 64 * 1024;

/// What is asked about a proxy: the line `luz-net check` reads.
#[derive(Clone, Copy, Serialize)]
pub struct Question<'a> {
    /// With its password.
    pub url: &'a str,
    /// The service that tells the exit address, instead of the program's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<&'a str>,
    /// An exit address whose place and system are known: they are not asked for again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known: Option<&'a str>,
}

impl<'a> Question<'a> {
    pub fn about(url: &'a str) -> Question<'a> {
        Question {
            url,
            service: None,
            known: None,
        }
    }
}

/// Why there is no answer. A proxy that does not work is an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    /// The runtime pack cannot check.
    NotSupported(String),
    Failed(String),
}

/// The line `luz-net check` answers.
#[derive(Deserialize)]
struct Answer {
    ok: bool,
    latency_ms: Option<u32>,
    exit_ip: Option<String>,
    country: Option<String>,
    city: Option<String>,
    time_zone: Option<String>,
    location: Option<ExitLocation>,
    network: Option<String>,
    system: Option<ExitSystem>,
    /// Two connections of the check left by different addresses.
    #[serde(default)]
    several_exits: bool,
    #[serde(default)]
    udp: bool,
    error: Option<String>,
}

/// Checks a proxy with the `luz-net` beside `crosvm`.
pub(crate) fn run(crosvm: &Path, question: &Question) -> Result<ProxyCheck, CheckError> {
    let program = crosvm.with_file_name(NETSTACK_EXE);
    if !program.is_file() {
        let message = "the runtime pack has no network stack of its own, which checks proxies";
        return Err(CheckError::NotSupported(message.into()));
    }
    let failed = |error: std::io::Error| CheckError::Failed(format!("luz-net: {error}"));
    let mut command = Command::new(program);
    command
        .arg("check")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    luz_platform::process::without_window(&mut command);
    let mut child = command.spawn().map_err(failed)?;
    let (output, errors) = (read(child.stdout.take()), read(child.stderr.take()));
    if let Some(mut input) = child.stdin.take() {
        // An older luz-net may be gone already: its answer tells.
        if let Ok(line) = serde_json::to_string(question) {
            let _ = writeln!(input, "{line}");
        }
    }
    let ended = wait(&mut child);
    let (output, errors) = (output.join(), errors.join());
    if !ended {
        return Err(CheckError::Failed("luz-net did not end the check".into()));
    }
    answer(&output.unwrap_or_default(), &errors.unwrap_or_default())
}

fn read(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = pipe {
            // A read error ends the text where it is.
            let _ = pipe.take(MAX_ANSWER).read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// Whether the process ended by itself; it is gone either way.
fn wait(child: &mut Child) -> bool {
    let deadline = Instant::now() + LIMIT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if Instant::now() < deadline => thread::sleep(LOOK_EVERY),
            _ => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

fn answer(output: &str, errors: &str) -> Result<ProxyCheck, CheckError> {
    let line = output.lines().next().unwrap_or_default();
    match serde_json::from_str::<Answer>(line) {
        Ok(found) => Ok(ProxyCheck {
            ok: found.ok,
            checked_at_ms: now_ms(),
            latency_ms: found.latency_ms,
            exit_ip: found.exit_ip,
            country: found.country,
            city: found.city,
            time_zone: found.time_zone,
            location: found.location,
            network: found.network,
            system: found.system,
            exit_lasts_s: found.several_exits.then_some(0),
            udp: found.udp,
            error: found.error,
        }),
        Err(_) if errors.contains(WITHOUT_CHECK) => {
            let message = "the runtime pack is older than the check of proxies: update it";
            Err(CheckError::NotSupported(message.into()))
        }
        // Not its text: nobody knows what a program that failed wrote about a proxy with a password.
        Err(_) => Err(CheckError::Failed("luz-net gave no answer".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_of_luz_net_is_the_result() {
        let line =
            r#"{"ok":true,"latency_ms":80,"exit_ip":"203.0.113.9","country":"NL","udp":true}"#;
        let found = answer(&format!("{line}\n"), "").unwrap();
        assert!(found.ok && found.udp && found.error.is_none() && found.checked_at_ms > 0);
        assert_eq!(
            (found.latency_ms, found.country.as_deref()),
            (Some(80), Some("NL"))
        );
        assert_eq!((found.city, found.exit_lasts_s), (None, None));
        let line = r#"{"ok":true,"exit_ip":"203.0.113.9","country":"NL","city":"Amsterdam","time_zone":"Europe/Amsterdam",
            "network":"AS64500 Example Networks","system":"linux","udp":false,"several_exits":true}"#;
        let found = answer(&line.replace('\n', ""), "").unwrap();
        assert_eq!(found.time_zone.as_deref(), Some("Europe/Amsterdam"));
        assert_eq!(
            (found.system, found.exit_lasts_s),
            (Some(ExitSystem::Linux), Some(0))
        );
        let line = r#"{"ok":false,"udp":false,"error":"h:1 does not answer"}"#;
        let found = answer(line, "").unwrap();
        assert_eq!(
            (found.ok, found.error.as_deref()),
            (false, Some("h:1 does not answer"))
        );
    }

    #[test]
    fn a_pack_that_cannot_check_is_not_a_proxy_that_fails() {
        let old = answer("", "12:00:00.000001 --pipe is required\n");
        assert!(matches!(old, Err(CheckError::NotSupported(why)) if why.contains("update it")));
        let broken = answer("", "panic: socks5://u:secret@h:1");
        assert!(matches!(broken, Err(CheckError::Failed(why)) if !why.contains("secret")));
        let nothing = run(
            Path::new("nowhere/crosvm.exe"),
            &Question::about("http://h:1"),
        );
        assert!(matches!(nothing, Err(CheckError::NotSupported(_))));
    }

    /// With a real one: `LUZ_NET=<folder with luz-net>`; the port is closed, nothing leaves the computer.
    #[test]
    fn a_built_luz_net_answers() {
        let Some(folder) = std::env::var_os("LUZ_NET") else {
            return;
        };
        let found = run(
            &Path::new(&folder).join("crosvm.exe"),
            &Question::about("socks5://u:secret@127.0.0.1:1"),
        );
        let found = found.unwrap();
        assert!(!found.ok && found.error.unwrap().contains("connection refused"));
    }
}
