// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The sound of one device (ADR 0036). crosvm (patch 0016) writes what Android plays to a pipe and reads what it records
//! from another; this crate serves both: the default speakers with a volume of the device's own, and as the microphone
//! silence, the computer's microphone or a WAV file. Programs of this computer can hear what Android plays too (ADR 0043).
//!
//! The computer's microphone is open only while it is chosen and an app records, and it is never chosen by itself: every
//! start of a device begins with silence.

#![forbid(unsafe_code)]

mod blocks;
mod format;
mod hearing;
mod listeners;
mod output;
mod queue;
mod recording;
mod volume;
mod wav;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use luz_platform::pipe::PipeListener;

pub use blocks::{BLOCK_FRAMES, CHANNELS, RATE};
pub use hearing::{Block, Hangup, Hearing, hear};
use listeners::Listeners;
use output::Output;
use recording::Recording;
pub use volume::Volume;
use wav::Wav;

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;
/// Hears the new state when something of it is different.
pub type OnChange = Arc<dyn Fn(Status) + Send + Sync>;

/// What an app of the device hears when it records.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Input {
    #[default]
    Silence,
    Microphone,
    File {
        path: PathBuf,
        /// From the start again after the end; else silence follows.
        repeat: bool,
    },
}

/// The chosen input, opened.
#[derive(Clone, Default)]
enum Source {
    #[default]
    Silence,
    Microphone,
    File {
        wav: Arc<Wav>,
        repeat: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// Android plays something (also while it is muted here).
    pub playing: bool,
    /// An app of the device records.
    pub recording: bool,
    pub volume: Volume,
    pub input: Input,
}

#[derive(Default)]
struct State {
    playing: bool,
    recording: bool,
    volume: Volume,
    input: Input,
    source: Source,
    /// Counts the choices of the input: a recording that runs takes the new one.
    chosen: u64,
}

impl State {
    fn status(&self) -> Status {
        Status {
            playing: self.playing,
            recording: self.recording,
            volume: self.volume,
            input: self.input.clone(),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the parts of the service share.
struct Shared {
    state: Mutex<State>,
    /// The name of the device, for the volume mixer.
    title: String,
    folder: PathBuf,
    changed: OnChange,
    log: Log,
}

impl Shared {
    fn set(&self, change: impl FnOnce(&mut State) -> bool) {
        let mut state = lock(&self.state);
        if change(&mut state) {
            let status = state.status();
            drop(state);
            (self.changed)(status);
        }
    }
}

pub struct Sound {
    shared: Arc<Shared>,
    output: Arc<Output>,
    listeners: Arc<Listeners>,
    endpoint: String,
}

impl Sound {
    /// Serves `pipe`, `<pipe>-in` and `<pipe>-listen` on threads of its own; the volume is kept in `folder`.
    pub fn serve(
        pipe: &str,
        title: &str,
        folder: &Path,
        log: Log,
        changed: OnChange,
    ) -> io::Result<Sound> {
        let state = State {
            volume: Volume::load(folder),
            ..State::default()
        };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            title: title.to_string(),
            folder: folder.to_path_buf(),
            changed,
            log,
        });
        let (plays, records) = (
            PipeListener::bind(pipe)?,
            PipeListener::bind(&format!("{pipe}-in"))?,
        );
        let endpoint = format!("{pipe}-listen");
        let listeners = Listeners::start(PipeListener::bind(&endpoint)?)?;
        let output = Output::start(shared.clone(), listeners.clone(), plays)?;
        Recording::start(shared.clone(), records)?;
        Ok(Sound {
            shared,
            output,
            listeners,
            endpoint,
        })
    }

    pub fn status(&self) -> Status {
        lock(&self.shared.state).status()
    }

    /// Where a program of this computer hears what Android plays ([`hear`]); the volume and the mute here do not change it.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// How many programs listen now.
    pub fn listening(&self) -> usize {
        self.listeners.count()
    }

    /// Whether Android plays something that somebody hears: on this computer or through [`Sound::endpoint`].
    pub fn heard(&self) -> bool {
        let state = lock(&self.shared.state);
        state.playing && (!state.volume.silent() || self.listening() > 0)
    }

    /// Sets the volume and keeps it for the next start.
    pub fn set_volume(&self, volume: Volume) {
        let mut stored = Ok(());
        self.shared.set(|state| {
            let other = state.volume != volume;
            state.volume = volume;
            if other {
                stored = volume.store(&self.shared.folder);
            }
            other
        });
        if let Err(error) = stored {
            (self.shared.log)(&format!("sound: the volume is not kept: {error}"));
        }
        self.output.wake();
    }

    /// Chooses what apps record, also for a recording that runs. A file is read here, whole.
    pub fn set_input(&self, input: Input) -> io::Result<()> {
        let source = match &input {
            Input::Silence => Source::Silence,
            Input::Microphone => Source::Microphone,
            Input::File { path, repeat } => Source::File {
                wav: Arc::new(Wav::open(path)?),
                repeat: *repeat,
            },
        };
        self.shared.set(|state| {
            state.chosen += 1;
            state.source = source;
            std::mem::replace(&mut state.input, input.clone()) != input
        });
        Ok(())
    }
}

#[cfg(all(test, windows))]
#[path = "service_tests.rs"]
mod tests;
#[cfg(all(test, windows))]
#[path = "listen_tests.rs"]
mod tests_of_listeners;
