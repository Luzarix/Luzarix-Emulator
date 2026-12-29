// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The process that decodes: it serves the pipe crosvm connects to when the device opens a decoder.
//!
//! It prints what the graphics card decodes once, then a line for each thing worth a log. It ends itself some time after the
//! last use: the graphics driver it loaded takes far more memory than a process that only waits, and the runtime starts
//! that one.

use std::io::{self, Write};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::media::decoder::{self, Codec, VideoDecoder};
use luz_platform::pipe::{PipeListener, PipeStream, PipeWriter};

use crate::intake::Intake;
use crate::{names, session, wire};

/// More open decoders at a time are refused: Android then takes its own.
const MOST_DECODERS: usize = 8;
/// More connections are closed at once.
const MOST_CONNECTIONS: usize = 32;
/// After the last use.
const LINGER: Duration = Duration::from_secs(30);
/// The process may use this much memory: a few 4K videos at a time.
const MOST_MEMORY: usize = 2 << 30;
/// An opening that took longer is worth a line: Android waits a few seconds, then it decodes by itself.
const LONG_OPENING: Duration = Duration::from_secs(1);
/// In front of the list of formats on the first line; [`crate::keeper`] reads it.
pub const CODECS: &str = "codecs ";
/// In front of the reason when the list could not be asked for.
pub const PROBLEM: &str = "problem ";
/// In front of the number of videos that are open, told at every change.
pub const OPEN: &str = "open ";

/// Who uses the process now.
#[derive(Default)]
struct Use {
    connections: usize,
    decoders: usize,
    /// The graphics driver is loaded.
    loaded: bool,
}

struct Shared {
    codecs: Vec<Codec>,
    using: Mutex<Use>,
    left: Condvar,
}

impl Shared {
    fn using(&self) -> MutexGuard<'_, Use> {
        self.using.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One decoder that counts, until dropped.
struct Place<'a>(&'a Shared);

impl<'a> Place<'a> {
    fn take(shared: &'a Shared) -> Option<Place<'a>> {
        let mut using = shared.using();
        if using.decoders >= MOST_DECODERS {
            return None;
        }
        using.decoders += 1;
        using.loaded = true;
        // Told under the lock, so that the last line is always the number now.
        say(&format!("{OPEN}{}", using.decoders));
        Some(Place(shared))
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut using = self.0.using();
        using.decoders -= 1;
        say(&format!("{OPEN}{}", using.decoders));
    }
}

/// Serves the decoders of one device on `pipe`, until nobody has used them for a while or the pipe cannot be served.
/// `known` is what an earlier process found.
pub fn run(pipe: &str, known: Option<&str>) -> io::Result<()> {
    luz_platform::process_tree::confine_this_process(MOST_MEMORY)?;
    // A video is late when a busy computer lets it wait; the work itself is the graphics card's. Without the right to it the
    // process decodes all the same.
    let _ = luz_platform::priority::raise_above_normal();
    let mut listener = PipeListener::bind(pipe)?;
    let codecs = match known {
        Some(known) => crate::codecs(known),
        None => decoder::hardware_codecs().unwrap_or_else(|problem| {
            say(&format!("{PROBLEM}{problem}"));
            Vec::new()
        }),
    };
    say(&format!("{CODECS}{}", names(&codecs)));
    let using = Mutex::new(Use {
        loaded: known.is_none(),
        ..Use::default()
    });
    let left = Condvar::new();
    let shared = Arc::new(Shared {
        codecs,
        using,
        left,
    });
    end_when_unused(shared.clone())?;
    loop {
        let stream = listener.accept()?;
        let mut using = shared.using();
        if using.connections >= MOST_CONNECTIONS {
            continue;
        }
        using.connections += 1;
        drop(using);
        let served = shared.clone();
        let started = thread::Builder::new().name("video".into()).spawn(move || {
            if let Err(error) = serve(&served, stream) {
                say(&format!("a connection ended: {error}"));
            }
            served.using().connections -= 1;
            served.left.notify_all();
        });
        if let Err(error) = started {
            say(&format!("no thread for a video: {error}"));
            shared.using().connections -= 1;
        }
    }
}

/// A line for the runtime. It may be gone; then this process ends with it.
fn say(line: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

fn end_when_unused(shared: Arc<Shared>) -> io::Result<()> {
    let watch = move || {
        let mut using = shared.using();
        loop {
            // Nothing is worth ending before the driver is loaded.
            let unused = using.connections == 0 && using.loaded;
            if !unused {
                using = shared
                    .left
                    .wait(using)
                    .unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            let waited = shared.left.wait_timeout(using, LINGER);
            let (guard, time) = waited.unwrap_or_else(PoisonError::into_inner);
            using = guard;
            if time.timed_out() && using.connections == 0 {
                std::process::exit(0);
            }
        }
    };
    let thread = thread::Builder::new().name("video-unused".into());
    thread.spawn(watch).map(|_| ())
}

fn serve(shared: &Shared, stream: PipeStream) -> io::Result<()> {
    let (mut from, mut to) = stream.split()?;
    let greeting = wire::read_greeting(&mut from)?;
    if greeting.asks_for_formats() {
        return wire::answer(&mut to, Ok(&names(&shared.codecs)));
    }
    let place = Place::take(shared);
    let opened = match (&place, greeting.codec) {
        _ if greeting.version != wire::VERSION => Err("another version of the protocol".into()),
        (_, None) => Err("an unknown format".into()),
        (None, _) => Err(format!("{MOST_DECODERS} videos are decoded already")),
        (Some(_), Some(codec)) if !shared.codecs.contains(&codec) => Err(format!(
            "the graphics card does not decode {}",
            codec.name()
        )),
        (Some(_), Some(codec)) => {
            let asked = Instant::now();
            let open = VideoDecoder::open(codec, greeting.width, greeting.height);
            let took = asked.elapsed();
            if took >= LONG_OPENING {
                say(&format!(
                    "opening {} took {} ms",
                    codec.name(),
                    took.as_millis()
                ));
            }
            open.map(|open| (codec, open))
        }
    };
    match opened {
        Ok((codec, decoder)) => {
            wire::answer(&mut to, Ok(""))?;
            let mut from = Intake::start(from)?;
            let ended = decode(&mut from, &mut to, codec, decoder)?;
            drop(place);
            if ended {
                // The device reads the reason, then it closes the connection.
                from.finish();
            }
            Ok(())
        }
        Err(reason) => {
            say(&format!("a video was refused: {reason}"));
            wire::answer(&mut to, Err(&reason))
        }
    }
}

/// `true` when the stream could not be decoded further and the device was told so.
fn decode(
    from: &mut Intake,
    to: &mut PipeWriter,
    codec: Codec,
    mut decoder: VideoDecoder,
) -> io::Result<bool> {
    match session::run(from, to, codec, &mut decoder) {
        Ok(None) => Ok(false),
        Ok(Some(reason)) => {
            say(&format!("a {} video ended: {reason}", codec.name()));
            Ok(true)
        }
        // The device closed the connection while a picture was on its way.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(false),
        Err(error) => Err(error),
    }
}
