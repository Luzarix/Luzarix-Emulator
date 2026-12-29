// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The runtime's side: one decoder process at a time, from the device's start to its end.

use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::process::{CODECS, OPEN, PROBLEM};
use crate::{Codec, codecs, names};

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// A process that lived this long did its work; one that ends sooner is started again later and later.
const LIVED: Duration = Duration::from_secs(20);
const FIRST_WAIT: Duration = Duration::from_millis(500);
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// What the device's apps get.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// The formats this computer decodes; `None` until it has been asked.
    pub codecs: Option<Vec<Codec>>,
    /// Why there are none, or why no process decodes now.
    pub problem: Option<String>,
}

#[derive(Default)]
struct State {
    status: Status,
    child: Option<Child>,
    /// The videos the process has open.
    open: usize,
    ended: bool,
}

struct Shared {
    program: PathBuf,
    pipe: String,
    log: Log,
    state: Mutex<State>,
    stop: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits `time`, or until the device ends.
    fn pause(&self, time: Duration) {
        let state = self.lock();
        let ended = self
            .stop
            .wait_timeout_while(state, time, |state| !state.ended);
        drop(ended.unwrap_or_else(PoisonError::into_inner));
    }

    /// Follows what the process prints.
    fn hear(&self, line: &str) {
        if let Some(found) = line.strip_prefix(CODECS.trim_end()) {
            let found = codecs(found.trim());
            let mut state = self.lock();
            if state.status.codecs.as_ref() != Some(&found) {
                let shown = if found.is_empty() {
                    "none".into()
                } else {
                    names(&found)
                };
                (self.log)(&format!("video: decoded here: {shown}"));
            }
            if !found.is_empty() {
                // This process works: what ended the one before it is in the log.
                state.status.problem = None;
            } else if state.status.problem.is_none() {
                state.status.problem = Some("no graphics card here decodes videos".into());
            }
            state.status.codecs = Some(found);
        } else if let Some(open) = line.strip_prefix(OPEN) {
            self.lock().open = open.trim().parse().unwrap_or(0);
        } else if let Some(problem) = line.strip_prefix(PROBLEM) {
            (self.log)(&format!("video: {problem}"));
            self.lock().status.problem = Some(problem.into());
        } else {
            (self.log)(&format!("video: {line}"));
        }
    }

    /// Runs one process to its end. `Err`: it did not start.
    fn run_one(&self) -> io::Result<String> {
        let mut command = Command::new(&self.program);
        command.args(["video-decoder", &self.pipe]);
        if let Some(known) = &self.lock().status.codecs {
            command.arg(names(known));
        }
        command.stdin(Stdio::null()).stdout(Stdio::piped());
        luz_platform::process::without_window(&mut command);
        let mut child = command.spawn()?;
        let output = child.stdout.take();
        {
            let mut state = self.lock();
            if state.ended {
                let _ = child.kill();
            }
            state.child = Some(child);
        }
        for line in output
            .into_iter()
            .flat_map(|out| BufReader::new(out).lines())
        {
            self.hear(&line?);
        }
        let child = {
            let mut state = self.lock();
            // Its videos ended with it.
            state.open = 0;
            state.child.take()
        };
        let status = child.map(|mut child| child.wait()).transpose()?;
        Ok(match status {
            Some(status) if !status.success() => status.to_string(),
            _ => String::new(),
        })
    }

    fn run(&self) {
        let mut wait = FIRST_WAIT;
        while !self.lock().ended {
            let started = Instant::now();
            let failed = match self.run_one() {
                Ok(end) if end.is_empty() => None,
                Ok(end) => Some(format!("the decoder's process ended: {end}")),
                Err(error) => Some(format!("the decoder's process: {error}")),
            };
            let mut state = self.lock();
            if state.ended {
                return;
            }
            let Some(failed) = failed else {
                // It ended itself after a while without videos; a small one takes its place at once.
                wait = FIRST_WAIT;
                continue;
            };
            (self.log)(&format!("video: {failed}"));
            state.status.problem = Some(failed);
            drop(state);
            wait = if started.elapsed() >= LIVED {
                FIRST_WAIT
            } else {
                (wait * 2).min(LONGEST_WAIT)
            };
            self.pause(wait);
        }
    }
}

/// Decodes the videos of one device until dropped.
pub struct VideoDecoding {
    shared: Arc<Shared>,
}

impl VideoDecoding {
    /// `program` is `luzvm`; `pipe` the one crosvm connects to for the device's connections to [`crate::HOST_PORT`].
    pub fn start(program: &Path, pipe: &str, log: Log) -> io::Result<VideoDecoding> {
        let shared = Arc::new(Shared {
            program: program.into(),
            pipe: pipe.into(),
            log,
            state: Mutex::default(),
            stop: Condvar::new(),
        });
        let keeper = shared.clone();
        let thread = thread::Builder::new().name("video-keeper".into());
        thread.spawn(move || keeper.run())?;
        Ok(VideoDecoding { shared })
    }

    pub fn status(&self) -> Status {
        self.shared.lock().status.clone()
    }

    /// An app of the device has a video open.
    pub fn in_use(&self) -> bool {
        self.shared.lock().open > 0
    }

    /// The process that decodes now.
    pub fn pid(&self) -> Option<u32> {
        self.shared.lock().child.as_ref().map(Child::id)
    }
}

impl Drop for VideoDecoding {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.ended = true;
        if let Some(child) = &mut state.child {
            let _ = child.kill();
        }
        drop(state);
        self.shared.stop.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> Shared {
        Shared {
            program: "luzvm".into(),
            pipe: String::new(),
            log: Arc::new(|_| {}),
            state: Mutex::default(),
            stop: Condvar::new(),
        }
    }

    #[test]
    fn the_list_of_formats_is_followed() {
        let shared = shared();
        assert_eq!(shared.lock().status.codecs, None);
        shared.hear("codecs avc,vp9");
        let status = shared.lock().status.clone();
        assert_eq!(status.codecs, Some(vec![Codec::Avc, Codec::Vp9]));
        assert_eq!(status.problem, None);
    }

    #[test]
    fn the_next_process_ends_the_problem_of_the_last() {
        let shared = shared();
        shared.hear("codecs avc");
        shared.lock().status.problem = Some("the decoder's process ended: exit code: 15".into());
        shared.hear("codecs avc");
        let status = shared.lock().status.clone();
        assert_eq!(status.codecs, Some(vec![Codec::Avc]));
        assert_eq!(status.problem, None);
    }

    #[test]
    fn open_videos_are_counted_and_not_logged() {
        let logged = Arc::new(Mutex::new(Vec::new()));
        let lines = logged.clone();
        let shared = Arc::new(Shared {
            log: Arc::new(move |line| lines.lock().unwrap().push(line.to_owned())),
            ..shared()
        });
        let decoding = VideoDecoding {
            shared: shared.clone(),
        };
        assert!(!decoding.in_use());
        for (line, used) in [("open 1", true), ("open 2", true), ("open 0", false)] {
            shared.hear(line);
            assert_eq!(decoding.in_use(), used, "{line}");
        }
        assert!(logged.lock().unwrap().is_empty());
    }

    #[test]
    fn an_empty_list_has_a_reason() {
        let silent = shared();
        silent.hear("codecs ");
        let status = silent.lock().status.clone();
        assert_eq!(status.codecs, Some(vec![]));
        assert!(status.problem.is_some());
        let told = shared();
        told.hear("problem this Windows has no media features");
        told.hear("codecs");
        let problem = told.lock().status.problem.clone();
        assert_eq!(
            problem.as_deref(),
            Some("this Windows has no media features")
        );
    }

    #[test]
    fn a_program_that_is_missing_does_not_end_the_device() {
        let log = Arc::new(|_: &str| {});
        let missing = Path::new("no-such-program");
        let Ok(decoding) = VideoDecoding::start(missing, "pipe", log) else {
            return;
        };
        let until = Instant::now() + Duration::from_secs(10);
        while decoding.status().problem.is_none() && Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(decoding.status().problem.is_some());
        assert_eq!(decoding.status().codecs, None);
    }
}
