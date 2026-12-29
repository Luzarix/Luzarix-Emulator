// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What Android plays, on the default speakers. The speakers are open only while something plays that is to be heard, so a
//! silent device costs nothing and the computer can go to sleep.

use std::io::{self, Read};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::pipe::{PipeListener, PipeReader};
use luz_platform::sound::Speaker;

use crate::format::{Format, Frame, HEADER};
use crate::listeners::Listeners;
use crate::queue::Queue;
use crate::{Shared, lock};

/// Nothing came for this long: Android plays nothing any more.
const QUIET: Duration = Duration::from_secs(2);
const LOOK: Duration = Duration::from_millis(500);
/// Before the next attempt when the speakers cannot be opened (none is plugged in).
const RETRY: Duration = Duration::from_secs(5);
/// A change of the volume takes this many frames, so that it does not click.
const RAMP: f32 = 480.0;

struct Sounding {
    queue: Queue,
    rate: u32,
    last: Option<Instant>,
}

pub struct Output {
    shared: Arc<Shared>,
    listeners: Arc<Listeners>,
    sounding: Mutex<Sounding>,
    news: Condvar,
}

impl Output {
    pub fn start(
        shared: Arc<Shared>,
        listeners: Arc<Listeners>,
        listener: PipeListener,
    ) -> io::Result<Arc<Output>> {
        let output = Arc::new(Output {
            shared,
            listeners,
            sounding: Mutex::new(Sounding {
                queue: Queue::new(0),
                rate: 0,
                last: None,
            }),
            news: Condvar::new(),
        });
        let reads = output.clone();
        thread::Builder::new()
            .name("sound-out".into())
            .spawn(move || reads.listen(listener))?;
        let plays = output.clone();
        thread::Builder::new()
            .name("sound-speakers".into())
            .spawn(move || plays.keep_speakers())?;
        Ok(output)
    }

    /// The volume changed: the speakers may be needed, or not any more.
    pub fn wake(&self) {
        self.news.notify_all();
    }

    fn listen(&self, mut listener: PipeListener) {
        loop {
            match listener
                .accept()
                .and_then(luz_platform::pipe::PipeStream::split)
            {
                Ok((reader, _writer)) => {
                    if let Err(error) = self.read(reader) {
                        (self.shared.log)(&format!("sound: {error}"));
                    }
                }
                Err(_) => thread::sleep(LOOK),
            }
        }
    }

    /// Reads periods until crosvm closes the pipe.
    fn read(&self, mut reader: PipeReader) -> io::Result<()> {
        let (mut header, mut payload) = ([0; HEADER], Vec::new());
        loop {
            match reader.read_exact(&mut header) {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                other => other?,
            }
            let (format, size) = Format::read(&header).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "unknown data on the pipe")
            })?;
            payload.resize(size, 0);
            reader.read_exact(&mut payload)?;
            self.take(format.rate, &format.frames(&payload));
        }
    }

    fn take(&self, rate: u32, frames: &[Frame]) {
        self.listeners.give(rate, frames);
        let mut sounding = lock(&self.sounding);
        if sounding.rate != rate {
            sounding.rate = rate;
            sounding.queue = Queue::new(rate);
        }
        sounding.queue.push(frames);
        let started = sounding.last.replace(Instant::now()).is_none();
        drop(sounding);
        if started {
            self.shared
                .set(|state| !std::mem::replace(&mut state.playing, true));
            self.news.notify_all();
        }
    }

    /// The rate of what plays now; `None` once nothing came for a while.
    fn rate(&self) -> Option<u32> {
        let mut sounding = lock(&self.sounding);
        let plays = sounding.last.is_some_and(|last| last.elapsed() < QUIET);
        if !plays && sounding.last.take().is_some() {
            sounding.rate = 0;
            drop(sounding);
            self.shared
                .set(|state| std::mem::replace(&mut state.playing, false));
            return None;
        }
        plays.then_some(sounding.rate)
    }

    fn wait(&self, time: Duration) {
        let sounding = lock(&self.sounding);
        if sounding.last.is_none() {
            drop(
                self.news
                    .wait(sounding)
                    .unwrap_or_else(PoisonError::into_inner),
            );
        } else {
            let waited = self.news.wait_timeout(sounding, time);
            drop(waited.unwrap_or_else(PoisonError::into_inner));
        }
    }

    fn keep_speakers(self: &Arc<Self>) {
        let mut open: Option<(Speaker, u32)> = None;
        let mut failed: Option<Instant> = None;
        loop {
            let heard = !lock(&self.shared.state).volume.silent();
            let wanted = self.rate().filter(|_| heard);
            open = open.filter(|(speaker, rate)| speaker.works() && Some(*rate) == wanted);
            let rest = failed.is_some_and(|at| at.elapsed() < RETRY);
            if let (Some(rate), None, false) = (wanted, &open, rest) {
                match self.open(rate) {
                    Ok(speaker) => (open, failed) = (Some((speaker, rate)), None),
                    Err(error) => {
                        if failed.replace(Instant::now()).is_none() {
                            (self.shared.log)(&format!("sound: no speakers: {error}"));
                        }
                    }
                }
            }
            self.wait(LOOK);
        }
    }

    fn open(self: &Arc<Self>, rate: u32) -> Result<Speaker, String> {
        let output = self.clone();
        let (mut gain, mut frames) = (0.0, Vec::new());
        let fill = move |out: &mut [f32]| {
            frames.resize(out.len() / 2, [0.0; 2]);
            lock(&output.sounding).queue.pull(&mut frames);
            let wanted = lock(&output.shared.state).volume.gain();
            for (out, frame) in out.as_chunks_mut::<2>().0.iter_mut().zip(&frames) {
                gain = towards(gain, wanted);
                out[0] = frame[0] * gain;
                out[1] = frame[1] * gain;
            }
        };
        Speaker::open(rate, &self.shared.title, Box::new(fill))
    }
}

/// One frame's step of the volume.
fn towards(now: f32, wanted: f32) -> f32 {
    now + (wanted - now).clamp(-1.0 / RAMP, 1.0 / RAMP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_moves_in_small_steps_and_arrives() {
        let mut gain = 0.0;
        for _ in 0..480 {
            let next = towards(gain, 0.25);
            assert!(next - gain <= 1.0 / RAMP + f32::EPSILON);
            gain = next;
        }
        assert!((gain - 0.25).abs() < 1e-5);
    }
}
