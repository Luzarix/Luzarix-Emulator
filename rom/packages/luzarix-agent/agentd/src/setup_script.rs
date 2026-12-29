// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Runs a script of a layer (ADR 0033): by its path, never as text, in a process group of its own that is ended after
//! its time. Its output goes to the log, a bounded part of it.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

/// Lines of one stream that reach the log, and the length of one.
const LINES: usize = 200;
const LINE: u64 = 512;
const POLL: Duration = Duration::from_millis(50);
/// For the last lines after the end of the script; what it left running may keep its output open.
const LAST_LINES: Duration = Duration::from_millis(500);

/// Waits for the script; `Err` says how it failed. What it started in the background goes on after a normal end.
pub fn run(shell: &str, file: &Path, limit: Duration, line: &mut dyn FnMut(&str)) -> Result<(), String> {
    let mut child = Command::new(shell)
        .arg(file)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|e| format!("{shell}: {e}"))?;
    let (sender, lines) = channel();
    if let Some(stream) = child.stdout.take() {
        follow(stream, sender.clone());
    }
    if let Some(stream) = child.stderr.take() {
        follow(stream, sender);
    }
    let started = Instant::now();
    loop {
        show(&lines, line);
        match child.try_wait() {
            Ok(Some(status)) => {
                let end = Instant::now() + LAST_LINES;
                while Instant::now() < end && show(&lines, line) {}
                return if status.success() { Ok(()) } else { Err(format!("ended with {status}")) };
            }
            Ok(None) if started.elapsed() < limit => {}
            Ok(None) => {
                end_group(&mut child);
                return Err(format!("ended after its {} s", limit.as_secs()));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// Hands out what came within one poll; `false` once both streams are closed.
fn show(lines: &Receiver<String>, line: &mut dyn FnMut(&str)) -> bool {
    match lines.recv_timeout(POLL) {
        Ok(text) => {
            line(&text);
            lines.try_iter().for_each(|text| line(&text));
            true
        }
        Err(RecvTimeoutError::Timeout) => true,
        Err(RecvTimeoutError::Disconnected) => {
            // Not a busy loop while a script goes on that closed its output.
            thread::sleep(POLL);
            false
        }
    }
}

/// Reads a stream to its end, so that a script never waits for a full pipe.
fn follow(stream: impl Read + Send + 'static, lines: Sender<String>) {
    thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut sent = 0;
        loop {
            let mut part = Vec::new();
            match reader.by_ref().take(LINE).read_until(b'\n', &mut part) {
                Ok(0) | Err(_) => return,
                Ok(_) if sent > LINES => continue,
                Ok(_) => {}
            }
            sent += 1;
            let text = if sent > LINES { "(more output is not shown)".into() } else { String::from_utf8_lossy(&part) };
            let text: String = text.trim_end().chars().filter(|c| !c.is_control()).collect();
            if !text.is_empty() && lines.send(text).is_err() {
                sent = LINES + 1;
            }
        }
    });
}

fn end_group(child: &mut Child) {
    // SAFETY: a plain system call; the group is the child's own, which is not waited for yet, so its number is not reused.
    unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(name: &str, text: &str, limit: Duration) -> (Result<(), String>, Vec<String>, Duration) {
        let file = std::env::temp_dir().join(format!("agent-script-{name}-{}", std::process::id()));
        std::fs::write(&file, text).unwrap();
        let (mut lines, started) = (Vec::new(), Instant::now());
        let result = run("/bin/sh", &file, limit, &mut |line| lines.push(line.to_owned()));
        let _ = std::fs::remove_file(&file);
        (result, lines, started.elapsed())
    }

    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn output_and_failure_are_reported() {
        let (result, mut lines, _) = script("plain", "echo one; echo two >&2; exit 3", LONG);
        lines.sort();
        assert_eq!(lines, ["one", "two"]);
        assert!(result.unwrap_err().contains('3'));
        assert_eq!(script("true", "true", LONG).0, Ok(()));
    }

    #[test]
    fn output_is_bounded_and_never_blocks_the_script() {
        let (result, lines, _) = script("much", "i=0; while [ $i -lt 20000 ]; do echo line $i; i=$((i+1)); done", LONG);
        assert_eq!(result, Ok(()));
        assert_eq!(lines.len(), LINES + 1);
        assert!(lines[LINES].contains("not shown"));
    }

    #[test]
    fn a_script_and_what_it_started_end_after_the_time() {
        let text = "sleep 30 & echo $!; wait";
        let (result, lines, took) = script("slow", text, Duration::from_secs(1));
        assert!(result.unwrap_err().contains("1 s") && took < Duration::from_secs(5));
        let left = Path::new("/proc").join(&lines[0]).join("cmdline");
        // The kernel removes the process a moment after the signal; a zombie has no command line.
        let gone = || std::fs::read(&left).map_or(true, |line| line.is_empty());
        assert!((0..40).any(|_| gone() || { thread::sleep(POLL); false }), "{} is still there", left.display());
    }

    #[test]
    fn what_a_script_leaves_running_holds_nothing_up() {
        let (result, _, took) = script("background", "sleep 6 &", LONG);
        assert_eq!(result, Ok(()));
        assert!(took < Duration::from_secs(3), "{took:?}");
    }
}
