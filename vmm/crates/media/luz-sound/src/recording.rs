// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What apps of the device record. crosvm connects when an app starts, names the format and reads until it stops; samples
//! are sent by the computer's clock, silence too.

use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::pipe::{PipeListener, PipeStream};
use luz_platform::sound::Microphone;

use crate::format::{Format, Frame, HEADER};
use crate::queue::Queue;
use crate::{Shared, Source, lock};

const STEP: Duration = Duration::from_millis(10);
/// After a longer stop (the computer slept) the recording goes on from now.
const BEHIND: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(5);

/// The open microphone with what it recorded.
struct Live {
    microphone: Option<Microphone>,
    queue: Arc<Mutex<Queue>>,
    tried: Instant,
}

/// Where the samples of one recording come from.
struct Tap {
    source: Source,
    chosen: u64,
    live: Option<Live>,
    /// Frames of a file that were sent.
    sent: u64,
}

pub struct Recording {
    shared: Arc<Shared>,
}

impl Recording {
    pub fn start(shared: Arc<Shared>, mut listener: PipeListener) -> io::Result<()> {
        let recording = Recording { shared };
        thread::Builder::new()
            .name("sound-in".into())
            .spawn(move || {
                loop {
                    match listener.accept() {
                        Ok(stream) => recording.serve(stream),
                        Err(_) => thread::sleep(RETRY),
                    }
                }
            })?;
        Ok(())
    }

    /// One recording. Its end is an error of the pipe: crosvm closes it.
    fn serve(&self, stream: PipeStream) {
        let Ok((mut reader, mut writer)) = stream.split() else {
            return;
        };
        let mut header = [0; HEADER];
        if reader.read_exact(&mut header).is_err() {
            return;
        }
        let Some((format, _)) = Format::read(&header) else {
            (self.shared.log)("sound: unknown data on the recording pipe");
            return;
        };
        self.shared
            .set(|state| !std::mem::replace(&mut state.recording, true));
        let _ = self.send(format, &mut writer);
        self.shared
            .set(|state| std::mem::replace(&mut state.recording, false));
    }

    fn send(&self, format: Format, writer: &mut impl Write) -> io::Result<()> {
        let rate = u64::from(format.rate);
        let mut tap = self.tap(format.rate);
        let (mut started, mut sent) = (Instant::now(), 0);
        loop {
            thread::sleep(STEP);
            if lock(&self.shared.state).chosen != tap.chosen {
                tap = self.tap(format.rate);
            }
            let due = started.elapsed().as_micros() as u64 * rate / 1_000_000;
            let mut count = due - sent;
            if count > rate * BEHIND.as_millis() as u64 / 1000 {
                (started, sent) = (Instant::now(), 0);
                count = rate / 100;
            }
            sent += count;
            let mut frames = vec![[0.0; 2]; count as usize];
            self.fill(&mut tap, format.rate, &mut frames);
            writer.write_all(&format.bytes(&frames))?;
        }
    }

    /// The input chosen now.
    fn tap(&self, rate: u32) -> Tap {
        let (source, chosen) = {
            let state = lock(&self.shared.state);
            (state.source.clone(), state.chosen)
        };
        let live = matches!(source, Source::Microphone).then(|| self.listen(rate));
        Tap {
            source,
            chosen,
            live,
            sent: 0,
        }
    }

    fn listen(&self, rate: u32) -> Live {
        let queue = Arc::new(Mutex::new(Queue::new(rate)));
        let heard = queue.clone();
        let take = move |samples: &[f32]| {
            let frames: &[Frame] = samples.as_chunks::<2>().0;
            lock(&heard).push(frames);
        };
        let microphone = Microphone::open(rate, &self.shared.title, Box::new(take));
        if let Err(error) = &microphone {
            (self.shared.log)(&format!("sound: no microphone: {error}"));
        }
        Live {
            microphone: microphone.ok(),
            queue,
            tried: Instant::now(),
        }
    }

    fn fill(&self, tap: &mut Tap, rate: u32, out: &mut [Frame]) {
        if let Source::File { wav, repeat } = &tap.source {
            for frame in out.iter_mut() {
                *frame = wav.frame(tap.sent, rate, *repeat).unwrap_or_default();
                tap.sent += 1;
            }
        }
        if let Some(live) = &mut tap.live {
            lock(&live.queue).pull(out);
            let works = live.microphone.as_ref().is_some_and(Microphone::works);
            if !works && live.tried.elapsed() > RETRY {
                *live = self.listen(rate);
            }
        }
    }
}
