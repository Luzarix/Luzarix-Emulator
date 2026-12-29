// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the threads of the cameras share.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use luz_platform::pictures::Picture;

use crate::wire::CAMERAS;
use crate::{Log, OnChange, Source, Status, Turns};

/// A webcam stays on this long after the last camera closed: an app that goes from the back camera to the front one closes
/// the first before it opens the second.
const LINGER: Duration = Duration::from_secs(2);
/// How often a waiting thread looks at what no other thread tells it.
const LOOK: Duration = Duration::from_millis(100);

/// What both cameras show now.
#[derive(Clone)]
pub enum Shown {
    /// The device's own test picture.
    Own,
    /// All of the picture, with black borders.
    Whole(Arc<Picture>),
    /// The middle of the picture, as much as the camera's sensor sees.
    Middle(Arc<Picture>),
}

impl Shown {
    /// While a source has given nothing yet.
    pub fn black() -> Shown {
        Shown::Middle(Arc::new(Picture::black(640, 480)))
    }
}

/// One camera of the device.
#[derive(Default, Clone, Copy)]
pub struct Lens {
    pub open: bool,
    /// The device waits for a picture.
    pub asked: bool,
    /// The number of the picture it has, and the turns it was made for.
    pub sent: Option<(u64, u8)>,
}

pub struct State {
    pub ready: bool,
    pub lenses: [Lens; CAMERAS],
    pub source: Source,
    /// Counts the choices of a source: what is read for an earlier one is dropped.
    pub choice: u64,
    /// A thread reads a moving source.
    pub filming: bool,
    pub shown: Shown,
    /// Counts what was shown.
    pub number: u64,
    problem: Option<String>,
    closed_at: Option<Instant>,
    pub ended: bool,
}

impl State {
    pub fn in_use(&self) -> bool {
        self.lenses.iter().any(|lens| lens.open)
    }

    pub fn status(&self) -> Status {
        Status {
            ready: self.ready,
            back: self.lenses[0].open,
            front: self.lenses[1].open,
            source: self.source.clone(),
            problem: self.problem.clone(),
        }
    }

    pub fn show(&mut self, shown: Shown) {
        self.shown = shown;
        self.number += 1;
    }

    /// Whether the moving source of `choice` is to be read on.
    fn films(&self, choice: u64) -> bool {
        let lingers = self.closed_at.is_some_and(|at| at.elapsed() < LINGER);
        !self.ended && self.choice == choice && (self.in_use() || lingers)
    }
}

pub struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    pub turns: Turns,
    pub log: Log,
    changed: OnChange,
}

impl Shared {
    pub fn new(turns: Turns, log: Log, changed: OnChange) -> Shared {
        let state = State {
            ready: false,
            lenses: [Lens::default(); CAMERAS],
            source: Source::default(),
            choice: 0,
            filming: false,
            shown: Shown::Own,
            number: 0,
            problem: None,
            closed_at: None,
            ended: false,
        };
        Shared {
            state: Mutex::new(state),
            wake: Condvar::new(),
            turns,
            log,
            changed,
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state, wakes the threads and tells the listener when the status is another one.
    pub fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.lock();
        let before = state.status();
        let used = state.in_use();
        change(&mut state);
        if used != state.in_use() {
            state.closed_at = used.then(Instant::now);
        }
        let now = state.status();
        drop(state);
        self.wake.notify_all();
        if now != before {
            (self.changed)(now);
        }
    }

    /// Waits for a change, but not longer than it takes to look at what changes unheard.
    pub fn wait<'a>(
        &self,
        state: MutexGuard<'a, State>,
        at_most: Duration,
    ) -> MutexGuard<'a, State> {
        let waited = self.wake.wait_timeout(state, at_most.min(LOOK));
        waited.unwrap_or_else(PoisonError::into_inner).0
    }

    pub fn choose(&self, source: Source, shown: Shown) {
        self.change(|state| {
            state.source = source;
            state.choice += 1;
            state.problem = None;
            state.show(shown);
        });
    }

    pub fn end(&self) {
        self.change(|state| state.ended = true);
    }

    /// The next picture of the moving source of `choice`, or why there is none.
    pub fn film(&self, choice: u64, picture: Result<Picture, String>) {
        self.change(|state| {
            if state.choice != choice {
                return;
            }
            state.problem = picture.as_ref().err().cloned();
            state.show(picture.map_or_else(|_| Shown::black(), |p| Shown::Middle(Arc::new(p))));
        });
    }

    /// Waits until `due`, or for ever; `false` once the source of `choice` is not to be read any more.
    pub fn pause(&self, choice: u64, due: Option<Instant>) -> bool {
        let mut state = self.lock();
        while state.films(choice) {
            let left = due.map_or(LOOK, |due| due.saturating_duration_since(Instant::now()));
            if left.is_zero() {
                return true;
            }
            state = self.wait(state, left);
        }
        false
    }
}
