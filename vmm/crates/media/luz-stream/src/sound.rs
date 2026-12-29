// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The sound of a stream (ADR 0043): a thread reads the device's blocks (`audio.listen`) and wakes the stream's thread, which
//! encodes and sends them. What goes wrong with the sound costs the sound only: the picture goes on.

use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::media::Codec;
use luz_platform::shared::monotonic_us;
use luz_sound::{Block, Hangup, hear};

use crate::packets::Packets;
use crate::whip::{Offer, Refused, Session};
use crate::{Options, Update};

/// The device's pipe is there while the device runs.
const CONNECT: Duration = Duration::from_millis(500);
/// Blocks on their way to the stream's thread; more wait in the device's runtime, which drops the oldest.
const WAITING: usize = 32;

/// Connects with a sound track when one was asked for. A server that does not take it gets the picture alone, and the reason
/// comes with the session.
///
/// Both offers have the same `codecs`: the sound is what the second one is about. A server that answered and takes none of the
/// codecs would say the same again, so there is no second offer then.
pub fn connect(options: &Options, codecs: &[Codec]) -> Result<(Session, Option<String>), String> {
    let offer = Offer {
        url: &options.url,
        token: options.token.as_deref(),
        only: options.only,
        codecs,
        sound: options.sound.is_some(),
    };
    let with_sound = match Session::connect(&offer) {
        Ok(session) => {
            let refused = offer.sound && !session.takes_sound();
            let reason = refused.then(|| "the WHIP server refused the sound track".into());
            return Ok((session, reason));
        }
        Err(Refused::Offer(error)) if offer.sound => error,
        Err(Refused::Offer(error) | Refused::Codecs(error)) => return Err(error),
    };
    // Some servers answer an offer with a track they do not know with an error. When the picture alone fails too, that
    // error counts.
    let alone = Offer {
        sound: false,
        ..offer
    };
    match Session::connect(&alone) {
        Ok(session) => {
            let reason = format!("the WHIP server refused the offer with sound: {with_sound}");
            Ok((session, Some(reason)))
        }
        Err(Refused::Offer(error) | Refused::Codecs(error)) => Err(error),
    }
}

/// Begins the sound of a session that is live; `None` when the server or the device gives none.
pub fn start(options: &Options, session: &Session, on_update: &dyn Fn(Update)) -> Option<Track> {
    let endpoint = options.sound.as_ref()?;
    if !session.takes_sound() {
        return None; // told when it connected
    }
    Track::listen(endpoint, session)
        .inspect_err(|reason| {
            on_update(Update::NoSound {
                reason: reason.clone(),
            });
        })
        .ok()
}

/// Sends the sound that is there; without a word more once it went wrong.
pub fn send(track: &mut Option<Track>, session: &mut Session, on_update: &dyn Fn(Update)) {
    if let Some(Err(reason)) = track.as_mut().map(|track| track.send(session)) {
        *track = None;
        on_update(Update::NoSound { reason });
    }
}

/// The sound track while it is sent.
pub struct Track {
    packets: Packets,
    // Before `_hangup`: a reader that waits for room here ends first.
    blocks: Receiver<Block>,
    _hangup: Hangup,
}

impl Track {
    /// Listens to the device at `endpoint`; each block wakes `session`.
    fn listen(endpoint: &str, session: &Session) -> Result<Track, String> {
        let packets = Packets::new()?;
        let waker = session.waker().map_err(|e| format!("UDP socket: {e}"))?;
        let (mut hearing, hangup) =
            hear(endpoint, CONNECT).map_err(|e| format!("the device gives no sound: {e}"))?;
        let (sender, blocks) = sync_channel(WAITING);
        thread::Builder::new()
            .name("luz-stream-sound".into())
            .spawn(move || {
                while let Ok(block) = hearing.block() {
                    if sender.send(block).is_err() {
                        break;
                    }
                    waker.wake();
                }
                drop(sender);
                waker.wake();
            })
            .map_err(|e| e.to_string())?;
        Ok(Track {
            packets,
            blocks,
            _hangup: hangup,
        })
    }

    /// Sends what came since the last call, and silence that is due.
    fn send(&mut self, session: &mut Session) -> Result<(), String> {
        loop {
            match self.blocks.try_recv() {
                Ok(block) => {
                    for packet in self.packets.push(&block)? {
                        session.write_sound(packet)?;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err("the device's sound ended".into()),
            }
        }
        for packet in self.packets.silence(monotonic_us())? {
            session.write_sound(packet)?;
        }
        Ok(())
    }

    /// When [`send`] has silence to send, unless a block comes before.
    pub fn due(&self) -> Instant {
        let wait = self.packets.due().saturating_sub(monotonic_us());
        Instant::now() + Duration::from_micros(wait)
    }
}
