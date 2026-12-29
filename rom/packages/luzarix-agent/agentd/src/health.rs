// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `health.read`: what went wrong inside Android (the host's side is LVMP 1.6 `vm.health`).
//!
//! Two watchers start with the agent and keep what they find as numbered entries:
//! - Android's event log (`logcat -b events`, from the start of its buffer): `am_anr` (`anr`), `am_crash`
//!   (`crash`), and every `boot_progress_system_run` after the first (`system_restart`: the framework started
//!   again without a reboot);
//! - the kernel log (`/dev/kmsg`, from the start of its buffer): init services that exit with an error or a signal
//!   (`service_exit`; the host decides when that is a restart loop).
//!
//! `health.read {after?}` returns the entries numbered above `after`, the agent's `started_ms` (a new value means
//! the agent started again and numbers from 1) and the guest's memory from `/proc/meminfo`.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::ops::Outcome;

const KEPT: usize = 512;
const REASON_LIMIT: usize = 512;
const RETRY: Duration = Duration::from_secs(5);

struct Entry {
    seq: u64,
    kind: &'static str,
    process: String,
    reason: String,
    at_ms: u64,
}

struct Journal {
    started_ms: u64,
    seq: u64,
    entries: VecDeque<Entry>,
}

static JOURNAL: Mutex<Journal> = Mutex::new(Journal { started_ms: 0, seq: 0, entries: VecDeque::new() });

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn note(kind: &'static str, process: &str, reason: &str, at_ms: u64) {
    let Ok(mut journal) = JOURNAL.lock() else { return };
    journal.seq += 1;
    let seq = journal.seq;
    let reason: String = reason.trim().chars().take(REASON_LIMIT).collect();
    journal.entries.push_back(Entry { seq, kind, process: process.trim().to_owned(), reason, at_ms });
    if journal.entries.len() > KEPT {
        journal.entries.pop_front();
    }
}

/// Starts both watchers; called once when the agent starts.
pub fn start() {
    if let Ok(mut journal) = JOURNAL.lock() {
        journal.started_ms = now_ms();
    }
    thread::spawn(watch_events);
    thread::spawn(watch_kmsg);
}

pub fn read(params: &Value) -> Outcome {
    let after = params.get("after").and_then(Value::as_u64).unwrap_or(0);
    let journal = JOURNAL.lock().map_err(|_| ("internal_error", "health journal poisoned".to_owned()))?;
    let entries: Vec<Value> = journal
        .entries
        .iter()
        .filter(|entry| entry.seq > after)
        .map(|e| json!({"seq": e.seq, "kind": e.kind, "process": e.process, "reason": e.reason, "at_ms": e.at_ms}))
        .collect();
    Ok(json!({"started_ms": journal.started_ms, "seq": journal.seq, "entries": entries, "memory": memory()}))
}

fn memory() -> Value {
    match (crate::memory::known("MemTotal:"), crate::memory::known("MemAvailable:")) {
        (Some(total), Some(available)) => json!({"total_kb": total, "available_kb": available}),
        _ => Value::Null,
    }
}

/// Follows the event log; started again when logcat ends (lines already seen are skipped by their time).
fn watch_events() {
    let mut last_epoch = 0.0_f64;
    let mut system_runs = 0_u32;
    loop {
        let child = Command::new("/system/bin/logcat")
            .args(["-b", "events", "-v", "epoch"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            if let Some(stdout) = child.stdout.take() {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let Some(event) = parse_event(&line) else { continue };
                    if event.epoch <= last_epoch {
                        continue;
                    }
                    last_epoch = event.epoch;
                    let at_ms = (event.epoch * 1000.0) as u64;
                    match event.tag {
                        "am_anr" => {
                            if let Some((process, reason)) = anr(event.message) {
                                note("anr", process, reason, at_ms);
                            }
                        }
                        "am_crash" => {
                            if let Some((process, reason)) = crash(event.message) {
                                note("crash", process, &reason, at_ms);
                            }
                        }
                        "boot_progress_system_run" => {
                            system_runs += 1;
                            if system_runs > 1 {
                                note("system_restart", "system", "the framework started again", at_ms);
                            }
                        }
                        _ => {}
                    }
                }
            }
            let _ = child.wait();
        }
        thread::sleep(RETRY);
    }
}

pub struct Event<'a> {
    pub epoch: f64,
    pub tag: &'a str,
    pub message: &'a str,
}

/// `<epoch> <pid> <tid> <priority> <tag>: <message>` (`logcat -v epoch`).
pub fn parse_event(line: &str) -> Option<Event<'_>> {
    let mut fields = line.split_whitespace();
    let epoch: f64 = fields.next()?.parse().ok()?;
    fields.next()?; // pid
    fields.next()?; // tid
    fields.next()?; // priority
    let tag = fields.next()?.trim_end_matches(':');
    let colon = line.find(tag)? + tag.len();
    let message = line[colon..].trim_start().strip_prefix(':')?.trim();
    Some(Event { epoch, tag, message })
}

/// `am_anr`: `[user, pid, package, flags, reason]`.
pub fn anr(message: &str) -> Option<(&str, &str)> {
    let inner = message.strip_prefix('[')?.strip_suffix(']')?;
    let fields: Vec<&str> = inner.splitn(5, ',').collect();
    Some((fields.get(2)?, fields.get(4).copied().unwrap_or("")))
}

/// `am_crash`: `[user, pid, process, flags, exception, message, file, line, recoverable]`; the message may
/// hold commas.
pub fn crash(message: &str) -> Option<(&str, String)> {
    let inner = message.strip_prefix('[')?.strip_suffix(']')?;
    let fields: Vec<&str> = inner.splitn(6, ',').collect();
    let process = fields.get(2)?;
    let exception = fields.get(4).copied().unwrap_or("");
    let rest = fields.get(5).copied().unwrap_or("");
    let text = rest.rsplitn(4, ',').last().unwrap_or("");
    Some((process, if text.is_empty() { exception.to_owned() } else { format!("{exception}: {text}") }))
}

/// Unix time in milliseconds when the guest booted (`/proc/uptime` is the boot clock of kernel log records).
fn boot_ms() -> u64 {
    let uptime = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
    let seconds: f64 = uptime.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    now_ms().saturating_sub((seconds * 1000.0) as u64)
}

/// Follows the kernel log for init services that end with an error; a record's time is its own (an agent
/// started again reads the same records with the same times).
fn watch_kmsg() {
    let booted_ms = boot_ms();
    loop {
        if let Ok(mut kmsg) = File::open("/dev/kmsg") {
            let mut record = vec![0_u8; 8192];
            loop {
                match kmsg.read(&mut record) {
                    Ok(0) => break,
                    Ok(size) => {
                        let text = String::from_utf8_lossy(&record[..size]);
                        if let Some((service, reason)) = service_exit(&text) {
                            note("service_exit", service, reason, booted_ms + record_us(&text) / 1000);
                        }
                    }
                    // EPIPE: records were overwritten before this reader got them; reading goes on.
                    Err(error) if error.raw_os_error() == Some(32) => continue,
                    Err(_) => break,
                }
            }
        }
        thread::sleep(RETRY);
    }
}

/// `<priority>,<sequence>,<microseconds since boot>,<flags>;<message>`.
pub fn record_us(record: &str) -> u64 {
    record.split(',').nth(2).and_then(|us| us.parse().ok()).unwrap_or(0)
}

/// `init: Service 'name' (pid N) exited with status S …` or `… killed by signal S …`; status 0 is no trouble.
pub fn service_exit(record: &str) -> Option<(&str, &str)> {
    let message = record.split_once(';').map_or(record, |(_, message)| message).trim();
    let rest = message.strip_prefix("init: Service '")?;
    let (service, rest) = rest.split_once('\'')?;
    let reason = rest.split_once(") ")?.1.trim();
    let failed = reason.starts_with("exited with status") && !reason.starts_with("exited with status 0")
        || reason.contains("signal");
    failed.then_some((service, reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_anr_names_the_package_and_the_reason() {
        let line = "1764772250.372   848 10366 I am_anr  : [0,10228,com.android.phone,818429517,Process \
                    ProcessRecord{2f6a496 10228:com.android.phone/1001} failed to complete startup]";
        let event = parse_event(line).unwrap();
        assert_eq!(event.tag, "am_anr");
        assert!((event.epoch - 1764772250.372).abs() < 1e-6);
        let (process, reason) = anr(event.message).unwrap();
        assert_eq!(process, "com.android.phone");
        assert!(reason.ends_with("failed to complete startup"));
    }

    #[test]
    fn a_crash_keeps_commas_of_its_message() {
        let message = "[0,4321,com.example.app,952745541,java.lang.IllegalStateException,bad state, really,\
                       Main.java,42,0]";
        let (process, reason) = crash(message).unwrap();
        assert_eq!(process, "com.example.app");
        assert_eq!(reason, "java.lang.IllegalStateException: bad state, really");
    }

    #[test]
    fn single_values_parse_too() {
        let event = parse_event("1764772250.372   848   848 I boot_progress_system_run: 12345").unwrap();
        assert_eq!((event.tag, event.message), ("boot_progress_system_run", "12345"));
        assert!(parse_event("--------- beginning of events").is_none());
    }

    #[test]
    fn only_failing_service_exits_count() {
        let failed = "3,812,40123456,-;init: Service 'vendor.ril-daemon' (pid 512) exited with status 1";
        assert_eq!(service_exit(failed), Some(("vendor.ril-daemon", "exited with status 1")));
        assert_eq!(record_us(failed), 40_123_456);
        let killed = "6,900,50123456,-;init: Service 'bt_hci' (pid 77) received signal 9";
        assert_eq!(service_exit(killed), Some(("bt_hci", "received signal 9")));
        let clean = "6,901,50123457,-;init: Service 'apexd-snapshotde' (pid 290) exited with status 0 oneshot \
                     service took 0.02 seconds";
        assert_eq!(service_exit(clean), None);
        assert_eq!(service_exit("6,1,1,-;init: starting service 'x'..."), None);
    }
}
