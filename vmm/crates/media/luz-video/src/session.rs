// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One open decoder of an app: units in, answers out, until the device closes the connection.

use std::io::{self, Write};

use luz_platform::media::decoder::{Codec, Picture, VideoDecoder};

use crate::intake::Intake;
use crate::ledger::Ledger;
use crate::wire::{self, Asked};

/// The decoder's times are in 100 ns, those of the device in microseconds.
const TICKS: i64 = 10;

/// What a session needs of a decoder.
pub trait Decode {
    fn decode(
        &mut self,
        unit: &[u8],
        time: i64,
        shown: &mut dyn FnMut(Picture),
    ) -> Result<(), String>;
    fn drain(&mut self, shown: &mut dyn FnMut(Picture)) -> Result<(), String>;
    fn flush(&mut self) -> Result<(), String>;
    fn reuse(&mut self, nv12: Vec<u8>);
}

impl Decode for VideoDecoder {
    fn decode(
        &mut self,
        unit: &[u8],
        time: i64,
        shown: &mut dyn FnMut(Picture),
    ) -> Result<(), String> {
        VideoDecoder::decode(self, unit, time, shown)
    }

    fn drain(&mut self, shown: &mut dyn FnMut(Picture)) -> Result<(), String> {
        VideoDecoder::drain(self, shown)
    }

    fn flush(&mut self) -> Result<(), String> {
        VideoDecoder::flush(self)
    }

    fn reuse(&mut self, nv12: Vec<u8>) {
        VideoDecoder::reuse(self, nv12);
    }
}

/// Serves a decoder that was just opened. `Ok`: the device closed the connection, or it was told that the stream cannot be
/// decoded, with the reason.
pub fn run(
    from: &mut Intake,
    to: &mut impl Write,
    codec: Codec,
    decoder: &mut dyn Decode,
) -> io::Result<Option<String>> {
    let mut pictures = Vec::new();
    let mut ledger = Ledger::default();
    while let Some((asked, unit)) = from.next()? {
        let shown = &mut |picture| pictures.push(picture);
        let done = match asked {
            Asked::Unit { id, setup, time } => {
                if !setup {
                    ledger.enter(id, time);
                }
                decoder.decode(&unit, time.saturating_mul(TICKS), shown)
            }
            Asked::Drain { .. } => decoder.drain(shown),
            Asked::Flush => {
                ledger.close();
                decoder.flush()
            }
        };
        for picture in pictures.drain(..) {
            if let Some((unit, over)) = ledger.leave(picture.time / TICKS, codec.reorders()) {
                for id in over {
                    wire::no_picture(to, id)?;
                }
                wire::picture(to, unit.id, unit.time, &picture)?;
            }
            decoder.reuse(picture.nv12);
        }
        if let Err(reason) = done {
            wire::failed(to, &reason)?;
            return Ok(Some(reason));
        }
        if let Asked::Drain { id } = asked {
            for id in ledger.close() {
                wire::no_picture(to, id)?;
            }
            wire::drained(to, id)?;
        }
    }
    Ok(None)
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
