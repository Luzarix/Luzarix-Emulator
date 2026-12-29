// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One stream: the frame source, the encoder of the codec the server chose and the WHIP session, driven from one thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use luz_frames::FrameReader;
use luz_platform::media::encoder::Encoder;
use luz_platform::media::{Codec, Unit};
use luz_platform::shared::monotonic_us;

use crate::sound::{self, Track};
use crate::source::Source;
use crate::stats::Stats;
use crate::whip::Session;
use crate::{End, Options, Update, encoders};

/// Two pictures are at least so far apart: receivers take what has one time for one picture.
const APART_US: u64 = 1_000;
/// How often a frame that is being encoded is asked for, and how long after its publication.
const READY_EVERY: Duration = Duration::from_millis(2);
const READY_WITHIN_US: u64 = 200_000;
/// A session that does not connect in this time is refused.
const CONNECT_WAIT: Duration = Duration::from_secs(20);

pub fn run(
    options: &Options,
    stop: &AtomicBool,
    stats: &Stats,
    on_update: &dyn Fn(Update),
) -> (End, Option<String>) {
    let mut reader = match FrameReader::open(&options.ring) {
        Ok(reader) => reader,
        Err(error) => {
            return (
                End::DeviceStopped,
                Some(format!("no frames from the device: {error}")),
            );
        }
    };
    let offered = Source::open(&mut reader).and_then(|source| {
        let codecs = encoders::offered(source.adapter(), options.codec)?;
        Ok((source, codecs))
    });
    let (source, codecs) = match offered {
        Ok(found) => found,
        Err(error) => return (End::Error, Some(error)),
    };
    let (mut session, no_sound) = match sound::connect(options, &codecs) {
        Ok(connected) => connected,
        Err(error) => return (End::Server, Some(error)),
    };
    let (codec, encoder) = match open_encoder(&source, &mut session, options) {
        Ok(opened) => opened,
        Err(error) => {
            session.close();
            return (End::Error, Some(error));
        }
    };
    on_update(Update::Source {
        textures: source.adapter().is_some(),
        codec,
        encoder: encoder.name.clone(),
        hardware: encoder.hardware,
    });
    if let Some(reason) = no_sound {
        on_update(Update::NoSound { reason });
    }
    let mut pictures = Pictures {
        source,
        encoder,
        reader,
        stats,
        sent: 0,
        sent_us: monotonic_us(),
        again_us: 0,
    };
    let result = send(&mut session, &mut pictures, options, stop, on_update);
    session.close();
    result
}

/// The codec the server likes best, with its encoder. One that takes frames in general may still refuse this size: the next
/// codec of the answer then.
fn open_encoder(
    source: &Source,
    session: &mut Session,
    options: &Options,
) -> Result<(Codec, Encoder), String> {
    let mut refused = String::from("the WHIP server chose no codec");
    for codec in session.codecs() {
        match source.encoder(codec, options.fps, options.bitrate) {
            Ok(encoder) => {
                session.send_as(codec)?;
                return Ok((codec, encoder));
            }
            Err(error) => refused = error,
        }
    }
    Err(refused)
}

/// The frames of the ring on their way to the session.
struct Pictures<'a> {
    source: Source,
    encoder: Encoder,
    reader: FrameReader,
    stats: &'a Stats,
    /// The number and the time of the last frame sent.
    sent: u64,
    sent_us: u64,
    /// The time of the last frame that was not sent at its own.
    again_us: u64,
}

impl Pictures<'_> {
    /// Sends the newest frame when it is new; the same one again when the receiver wants a key frame (a still screen
    /// publishes nothing, and the ring keeps its newest frame until the next one).
    fn send(&mut self, session: &mut Session) -> Result<(), (End, Option<String>)> {
        let newest = self.reader.newest();
        let Some(meta) = newest.filter(|m| m.frame != self.sent || session.key_wanted) else {
            return Ok(());
        };
        // The time the frame was published; a picture that has stood since before the last one sent is shown now.
        let mut time_us = meta.time_us;
        if meta.frame == self.sent || time_us < self.sent_us + APART_US {
            time_us = monotonic_us().max(self.sent_us + APART_US);
            self.again_us = time_us;
        }
        let key = std::mem::take(&mut session.key_wanted);
        let encoded = self
            .source
            .encode(&mut self.encoder, &self.reader, &meta, time_us, key);
        let units = match encoded {
            Ok(Some(units)) => units,
            Ok(None) => {
                session.key_wanted |= key; // overwritten while read: the next one
                return Ok(());
            }
            Err(error) => return Err((End::Error, Some(error))),
        };
        (self.sent, self.sent_us) = (meta.frame, time_us);
        self.write(session, units)
    }

    /// Sends what the encoder finished since: on a screen that stands still from now on no next frame would bring it out.
    fn finish(&mut self, session: &mut Session) -> Result<(), (End, Option<String>)> {
        if !self.encoder.busy() {
            return Ok(());
        }
        let units = self.encoder.ready();
        self.write(session, units.map_err(|error| (End::Error, Some(error)))?)
    }

    fn write(
        &mut self,
        session: &mut Session,
        units: Vec<Unit>,
    ) -> Result<(), (End, Option<String>)> {
        for unit in units {
            session
                .write_picture(unit.time_us, unit.data)
                .map_err(|error| (End::Server, Some(error)))?;
            // From the frame's publication (the ring's clock is this host's monotonic clock) to WebRTC; a repeat for a key
            // frame says nothing about the stream's latency.
            if unit.time_us == self.again_us {
                self.stats.sent_again();
            } else {
                let latency = monotonic_us().saturating_sub(unit.time_us);
                self.stats.sent(latency);
            }
        }
        Ok(())
    }

    /// When the loop has to look for a finished picture.
    fn due(&self) -> Option<Instant> {
        // One that takes longer is asked at each frame's turn.
        let soon = monotonic_us() < self.sent_us + READY_WITHIN_US;
        (soon && self.encoder.busy()).then(|| Instant::now() + READY_EVERY)
    }
}

/// Sends frames and sound until stopped, the device stops or the session fails.
fn send(
    session: &mut Session,
    pictures: &mut Pictures,
    options: &Options,
    stop: &AtomicBool,
    on_update: &dyn Fn(Update),
) -> (End, Option<String>) {
    let interval = Duration::from_secs(1) / options.fps.max(1);
    let (started, mut next_frame, mut live) = (Instant::now(), Instant::now(), false);
    let mut track: Option<Track> = None;
    loop {
        if stop.load(Ordering::Acquire) {
            return (End::Stopped, None);
        }
        if pictures.reader.closed() {
            return (End::DeviceStopped, None);
        }
        if session.connected && !live {
            live = true;
            on_update(Update::Live);
            track = sound::start(options, session, on_update);
        }
        if !live && started.elapsed() > CONNECT_WAIT {
            let error = "the WebRTC session did not connect";
            return (End::Server, Some(error.into()));
        }
        // The sound first: it waits for no encoder of pictures.
        sound::send(&mut track, session, on_update);
        let mut sent = pictures.finish(session);
        if live && Instant::now() >= next_frame {
            next_frame = (next_frame + interval).max(Instant::now());
            sent = sent.and_then(|()| pictures.send(session));
        }
        if let Err(end) = sent {
            return end;
        }
        let wake = match session.flush() {
            Ok(_) if session.connected != live => continue,
            Ok(wake) if live => wake.min(next_frame),
            Ok(wake) => wake,
            Err(error) => return (End::Server, Some(error)),
        };
        let due = [track.as_ref().map(Track::due), pictures.due()];
        let wake = due.into_iter().flatten().fold(wake, Instant::min);
        if let Err(error) = session.receive(wake) {
            return (End::Server, Some(error));
        }
    }
}
