// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The other end of `audio.listen`: a program that hears a device.

use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use luz_platform::pipe::{PipeReader, PipeStream, PipeWriter};

use crate::blocks::{HEADER, SAMPLES};

/// How often and how long a hangup asks a reading half to end: one that starts to read at the same moment misses it once.
const ASK_EVERY: Duration = Duration::from_millis(5);
const ASK: usize = 200;

/// 10 ms of a device's sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// When it plays, in microseconds of the frame ring's clock.
    pub time_us: u64,
    /// Left and right in turn.
    pub samples: Vec<i16>,
}

#[derive(Default)]
struct Ends {
    hung_up: AtomicBool,
    /// Nobody reads any more.
    read: AtomicBool,
}

/// Reads the blocks.
pub struct Hearing {
    reader: PipeReader,
    ends: Arc<Ends>,
}

impl Drop for Hearing {
    fn drop(&mut self) {
        self.ends.read.store(true, Ordering::Release);
    }
}

/// Dropping it ends the connection, also while the other half waits for a block.
pub struct Hangup {
    writer: PipeWriter,
    ends: Arc<Ends>,
}

impl Drop for Hangup {
    fn drop(&mut self) {
        self.ends.hung_up.store(true, Ordering::Release);
        for _ in 0..ASK {
            self.writer.close();
            if self.ends.read.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(ASK_EVERY);
        }
    }
}

/// Connects to the endpoint `audio.listen` named.
pub fn hear(endpoint: &str, timeout: Duration) -> io::Result<(Hearing, Hangup)> {
    let (reader, writer) = PipeStream::connect(endpoint, timeout)?.split()?;
    let ends = Arc::new(Ends::default());
    let hearing = Hearing {
        reader,
        ends: ends.clone(),
    };
    Ok((hearing, Hangup { writer, ends }))
}

impl Hearing {
    /// Waits for the next block; an error when the device stopped or [`Hangup`] was dropped, and nothing comes after it.
    pub fn block(&mut self) -> io::Result<Block> {
        let block = if self.ends.hung_up.load(Ordering::Acquire) {
            Err(io::ErrorKind::ConnectionAborted.into())
        } else {
            self.read()
        };
        if block.is_err() {
            self.ends.read.store(true, Ordering::Release);
        }
        block
    }

    fn read(&mut self) -> io::Result<Block> {
        let mut header = [0; HEADER];
        self.reader.read_exact(&mut header)?;
        let (time, size) = header.split_at(8);
        let mut time_bytes = [0; 8];
        time_bytes.copy_from_slice(time);
        if size != (SAMPLES as u32).to_le_bytes() {
            let message = "blocks of another size";
            return Err(io::Error::new(io::ErrorKind::InvalidData, message));
        }
        let mut bytes = [0; SAMPLES];
        self.reader.read_exact(&mut bytes)?;
        let samples = bytes.as_chunks::<2>().0.iter();
        Ok(Block {
            time_us: u64::from_le_bytes(time_bytes),
            samples: samples.map(|sample| i16::from_le_bytes(*sample)).collect(),
        })
    }
}
