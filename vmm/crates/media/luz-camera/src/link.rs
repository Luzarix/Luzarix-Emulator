// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The connection to the device's cameras: one thread listens to what they tell, the other sends them pictures.

use std::io::{self, Read};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use luz_platform::pipe::{PipeReader, PipeStream, PipeWriter};

use crate::compose::compose;
use crate::filming;
use crate::state::{Lens, Shared, Shown, State};
use crate::wire::{self, CAMERAS, MESSAGE, PROTOCOL, Told};

/// Between two attempts: the camera HAL starts while Android does.
const AGAIN: Duration = Duration::from_secs(2);
const CONNECT: Duration = Duration::from_secs(1);

pub fn start(pipe: String, shared: Arc<Shared>) -> io::Result<()> {
    let run = move || {
        while !shared.lock().ended {
            if let Ok(stream) = PipeStream::connect(&pipe, CONNECT) {
                // How a connection ends says nothing: before Android listens every one ends at once.
                let _ = serve(&shared, stream);
            }
            thread::sleep(AGAIN);
        }
    };
    let thread = thread::Builder::new().name("camera".into());
    thread.spawn(run).map(|_| ())
}

fn serve(shared: &Arc<Shared>, stream: PipeStream) -> io::Result<()> {
    let (reader, mut writer) = stream.split()?;
    let listener = shared.clone();
    let thread = thread::Builder::new().name("camera-listen".into());
    let listening = thread.spawn(move || {
        let heard = listen(&listener, reader);
        listener.change(|state| {
            state.ready = false;
            state.lenses = [Lens::default(); CAMERAS];
        });
        heard
    })?;
    let sent = send(shared, &mut writer, || listening.is_finished());
    // Ends a read that still waits.
    writer.close();
    let _ = listening.join();
    sent
}

/// Follows what the cameras tell, until the connection ends.
fn listen(shared: &Arc<Shared>, mut reader: PipeReader) -> io::Result<()> {
    let mut message = [0; MESSAGE];
    loop {
        reader.read_exact(&mut message)?;
        match Told::read(message) {
            Some(Told::Hello(PROTOCOL)) => {
                (shared.log)("camera: connected");
                shared.change(|state| state.ready = true);
            }
            Some(Told::Hello(version)) => {
                (shared.log)(&format!("camera: the image speaks version {version}"));
                return Ok(());
            }
            Some(Told::Opened(camera)) => {
                shared.change(|state| {
                    state.lenses[camera] = Lens {
                        open: true,
                        asked: true,
                        sent: None,
                    };
                });
                filming::start(shared);
            }
            Some(Told::Closed(camera)) => {
                shared.change(|state| state.lenses[camera] = Lens::default());
            }
            Some(Told::Next(camera)) => shared.change(|state| state.lenses[camera].asked = true),
            None => {}
        }
    }
}

/// Which camera is to get a picture now.
fn due(state: &State, turns: u8) -> Option<usize> {
    let wanted = Some((state.number, turns));
    state
        .lenses
        .iter()
        .position(|lens| lens.open && lens.asked && lens.sent != wanted)
}

/// Sends each camera that waits the newest picture it has not got yet, until the connection ends.
fn send(shared: &Shared, writer: &mut PipeWriter, ended: impl Fn() -> bool) -> io::Result<()> {
    loop {
        let turns = (shared.turns)() % 4;
        let mut state = shared.lock();
        if state.ended || ended() {
            return Ok(());
        }
        let Some(camera) = due(&state, turns) else {
            drop(shared.wait(state, AGAIN));
            continue;
        };
        let (shown, number) = (state.shown.clone(), state.number);
        state.lenses[camera].sent = Some((number, turns));
        // Its own test picture is nothing the device takes and asks after.
        state.lenses[camera].asked = matches!(shown, Shown::Own);
        drop(state);
        let picture = match &shown {
            Shown::Own => None,
            Shown::Whole(picture) => Some(compose(picture, true, camera, turns)),
            Shown::Middle(picture) => Some(compose(picture, false, camera, turns)),
        };
        wire::send(writer, camera, picture.as_ref())?;
    }
}
