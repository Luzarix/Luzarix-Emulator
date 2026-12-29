// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The thread that reads a webcam or a video while an app uses a camera.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::pictures::Footage;

use crate::state::{Shared, Shown};
use crate::{LONGEST, Source};

/// A webcam another program has, or that was pulled out, is tried again this often.
const AGAIN: Duration = Duration::from_secs(2);

/// Starts reading when the source moves, an app uses a camera and nobody reads yet. One thread at a time: the next one
/// begins when the last one has let its webcam go.
pub fn start(shared: &Arc<Shared>) {
    let mut state = shared.lock();
    if state.filming || state.ended || !state.source.moves() || !state.in_use() {
        return;
    }
    state.filming = true;
    let (source, choice) = (state.source.clone(), state.choice);
    drop(state);
    let own = shared.clone();
    let thread = thread::Builder::new().name("camera-source".into());
    let started = thread.spawn(move || {
        run(&own, &source, choice);
        own.change(|state| {
            state.filming = false;
            if state.choice == choice {
                // The next app begins with a black picture, not with the last one of an hour ago.
                state.show(Shown::black());
            }
        });
        // Another source was chosen meanwhile, or a camera was opened a moment too late for this thread.
        start(&own);
    });
    if let Err(error) = started {
        shared.film(choice, Err(error.to_string()));
        shared.lock().filming = false;
    }
}

fn run(shared: &Shared, source: &Source, choice: u64) {
    while let Err(problem) = film(shared, source, choice) {
        (shared.log)(&format!("camera: {problem}"));
        shared.film(choice, Err(problem));
        let webcam = matches!(source, Source::Webcam(_));
        let due = webcam.then(|| Instant::now() + AGAIN);
        if !shared.pause(choice, due) {
            return;
        }
    }
}

/// Reads until nobody wants the pictures any more.
fn film(shared: &Shared, source: &Source, choice: u64) -> Result<(), String> {
    match source {
        Source::Webcam(webcam) => {
            let mut footage = Footage::webcam(&webcam.id, LONGEST)?;
            while shared.pause(choice, Some(Instant::now())) {
                let (_, picture) = footage.read()?.ok_or("the webcam stopped")?;
                shared.film(choice, Ok(picture));
            }
        }
        Source::Video { path, repeat } => {
            let mut footage = Footage::file(path, LONGEST)?;
            loop {
                if !play(shared, &mut footage, choice)? {
                    break;
                }
                if !repeat {
                    // The last picture stays.
                    shared.pause(choice, None);
                    break;
                }
                footage.rewind()?;
            }
        }
        Source::TestPicture | Source::Image(_) => {}
    }
    Ok(())
}

/// Plays the video once at its own speed; `false` when it was left before the end.
fn play(shared: &Shared, footage: &mut Footage, choice: u64) -> Result<bool, String> {
    let mut start = None;
    while let Some((time, picture)) = footage.read()? {
        let start = *start.get_or_insert_with(|| {
            Instant::now()
                .checked_sub(time)
                .unwrap_or_else(Instant::now)
        });
        if !shared.pause(choice, Some(start + time)) {
            return Ok(false);
        }
        shared.film(choice, Ok(picture));
    }
    if start.is_none() {
        return Err("the video has no picture".into());
    }
    Ok(true)
}
