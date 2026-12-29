// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! An encoder is tried in a process of its own, `<program> encoder-probe <adapter> <codec>`: the drivers stay out of the
//! service until a stream runs, and one that crashes or hangs costs an answer, not the service. A program that does not
//! offer the subcommand ([`probe_with`]) tries in itself.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::media::Codec;

use super::Found;
use super::answers::Key;

pub const SUBCOMMAND: &str = "encoder-probe";
/// A computer whose processor is busy with other work needs up to 9 s for what takes one else.
const TIMEOUT: Duration = Duration::from_secs(30);
const LOOK_EVERY: Duration = Duration::from_millis(10);
/// The adapter's word for pictures of the processor.
const PIXELS: &str = "pixels";
const RUNS: &str = "runs";
const REFUSED: &str = "refused";

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

/// Names the program that has the subcommand: the service itself. Once, before the first question.
pub fn probe_with(program: PathBuf) {
    let _ = PROGRAM.set(program); // a second one says the same
}

/// Whether the encoder of `key` runs, tried now.
pub(super) fn ask(key: Key) -> Result<Found, String> {
    match PROGRAM.get() {
        Some(program) => run(program, key, TIMEOUT),
        None => find(key),
    }
}

#[cfg(windows)]
fn find(key: Key) -> Result<Found, String> {
    let found = luz_platform::media::encoders::find(key.adapter, key.codec)?;
    Ok(Found {
        id: found.id,
        name: found.name,
    })
}

#[cfg(not(windows))]
fn find(_key: Key) -> Result<Found, String> {
    Err("streams are not available on this platform yet".into())
}

fn run(program: &Path, key: Key, limit: Duration) -> Result<Found, String> {
    let adapter = key
        .adapter
        .map_or(PIXELS.into(), |luid| format!("{luid:#x}"));
    let mut command = Command::new(program);
    command
        .args([SUBCOMMAND, &adapter, key.codec.word()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    luz_platform::process::without_window(&mut command);
    let name = key.codec.name();
    let mut child = command
        .spawn()
        .map_err(|e| format!("the {name} encoder could not be checked: {e}"))?;
    let mut pipe = child.stdout.take();
    let said = thread::spawn(move || {
        let mut said = Vec::new();
        if let Some(pipe) = &mut pipe {
            // An error ends the text where it is.
            let _ = pipe.read_to_end(&mut said);
        }
        String::from_utf8_lossy(&said).into_owned()
    });
    let end = Instant::now() + limit;
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("the {name} encoder does not answer"));
        }
        thread::sleep(LOOK_EVERY);
    }
    // What was said counts, also when the driver ended the process after it.
    read(&said.join().unwrap_or_default())
        .unwrap_or_else(|| Err(format!("the {name} encoder ended its test with a crash")))
}

/// The answer in the child's words; `None` when it did not get to the end of them.
fn read(said: &str) -> Option<Result<Found, String>> {
    let mut lines = said.strip_suffix('\n')?.lines();
    match (lines.next()?, lines.next(), lines.next()) {
        (RUNS, Some(id), Some(name)) => Some(Ok(Found {
            id: id.into(),
            name: name.into(),
        })),
        (REFUSED, Some(reason), None) => Some(Err(reason.into())),
        _ => None,
    }
}

/// The child: tries one encoder, `args` after the subcommand; returns the exit code. The caller ends the process with it at
/// once: what the driver still has to do then is not waited for.
pub fn probe_child(args: &[String], out: &mut dyn Write) -> i32 {
    let key = match args {
        [adapter, codec] => key_of(adapter, codec),
        _ => None,
    };
    let Some(key) = key else {
        return 2;
    };
    let line = |text: &str| text.replace(['\r', '\n'], " ");
    let words = match find(key) {
        Ok(found) => format!("{RUNS}\n{}\n{}\n", line(&found.id), line(&found.name)),
        Err(reason) => format!("{REFUSED}\n{}\n", line(&reason)),
    };
    // A closed stdout shows to the parent as a failed check.
    let told = out.write_all(words.as_bytes()).and_then(|()| out.flush());
    i32::from(told.is_err())
}

fn key_of(adapter: &str, codec: &str) -> Option<Key> {
    let adapter = match adapter.strip_prefix("0x") {
        Some(luid) => Some(u64::from_str_radix(luid, 16).ok()?),
        None if adapter == PIXELS => None,
        None => return None,
    };
    let codec = Codec::of_word(codec)?;
    Some(Key { adapter, codec })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEVC: Key = Key {
        adapter: Some(0xea46),
        codec: Codec::Hevc,
    };

    #[test]
    fn a_question_and_its_answer_are_read_back() {
        assert_eq!(key_of("0xea46", "hevc"), Some(HEVC));
        assert_eq!(key_of(PIXELS, "av1").map(|key| key.adapter), Some(None));
        assert!(key_of("ea46", "hevc").is_none() && key_of(PIXELS, "vp8").is_none());
        let found = read("runs\nan id\nHEVC Encoder\n").unwrap().unwrap();
        assert_eq!((&*found.id, &*found.name), ("an id", "HEVC Encoder"));
        assert_eq!(read("refused\nno such\n"), Some(Err("no such".into())));
        for cut in ["", "runs\n", "runs\nan id\nHE", "refused\n"] {
            assert_eq!(read(cut), None, "{cut:?}");
        }
    }

    #[test]
    fn a_child_says_whether_the_encoder_runs() {
        let mut said = Vec::new();
        let args = [PIXELS, "hevc"].map(String::from);
        assert_eq!(probe_child(&args, &mut said), 0);
        let said = String::from_utf8(said).unwrap();
        assert!(read(&said).is_some(), "{said:?}");
        assert_eq!(probe_child(&args[..1], &mut Vec::new()), 2);
    }

    #[cfg(windows)]
    #[test]
    fn a_child_that_fails_or_hangs_is_an_answer() {
        let refused = |program: &str, limit| run(Path::new(program), HEVC, limit).unwrap_err();
        let missing = refused("no-such-program", TIMEOUT);
        assert!(missing.contains("could not be checked"), "{missing}");
        // A program that says nothing of the kind.
        let silent = refused("where", TIMEOUT);
        assert!(silent.contains("crash"), "{silent}");
        let late = refused("where", Duration::ZERO);
        assert!(
            late.contains("does not answer") || late.contains("crash"),
            "{late}"
        );
    }
}
