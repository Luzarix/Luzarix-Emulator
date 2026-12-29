// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Programs of this computer that hear what Android plays (`audio.listen`, ADR 0043). Each has a queue of its own that loses
//! its oldest blocks when the program does not read, so nobody waits for a listener.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use luz_platform::pipe::{PipeListener, PipeReader, PipeStream, PipeWriter};
use luz_platform::shared::monotonic_us;

use crate::blocks::Blocks;
use crate::format::Frame;
use crate::lock;

/// Blocks that wait for one listener: 200 ms.
const WAITING: usize = 20;
/// More at once are turned away: each costs two threads.
const LISTENERS: usize = 16;
const RETRY: Duration = Duration::from_millis(500);

#[derive(Default)]
struct Waiting {
    blocks: VecDeque<Arc<[u8]>>,
    gone: bool,
}

#[derive(Default)]
struct Listener {
    waiting: Mutex<Waiting>,
    news: Condvar,
}

impl Listener {
    fn give(&self, block: Arc<[u8]>) {
        let mut waiting = lock(&self.waiting);
        if waiting.blocks.len() >= WAITING {
            waiting.blocks.pop_front();
        }
        waiting.blocks.push_back(block);
        drop(waiting);
        self.news.notify_one();
    }

    fn leave(&self) {
        lock(&self.waiting).gone = true;
        self.news.notify_one();
    }

    /// The next block; `None` when the program is gone.
    fn next(&self) -> Option<Arc<[u8]>> {
        let mut waiting = lock(&self.waiting);
        loop {
            if waiting.gone {
                return None;
            }
            if let Some(block) = waiting.blocks.pop_front() {
                return Some(block);
            }
            waiting = self
                .news
                .wait(waiting)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

#[derive(Default)]
struct Room {
    listeners: Vec<Arc<Listener>>,
    blocks: Blocks,
}

#[derive(Default)]
pub struct Listeners {
    room: Mutex<Room>,
}

impl Listeners {
    /// Serves `listener` on a thread of its own.
    pub fn start(mut listener: PipeListener) -> io::Result<Arc<Listeners>> {
        let listeners = Arc::new(Listeners::default());
        let serves = listeners.clone();
        thread::Builder::new()
            .name("sound-listen".into())
            .spawn(move || {
                loop {
                    let connected = listener.accept().and_then(PipeStream::split);
                    let served = connected.and_then(|(reader, writer)| serves.add(reader, writer));
                    if served.is_err() {
                        thread::sleep(RETRY);
                    }
                }
            })?;
        Ok(listeners)
    }

    /// How many listen now.
    pub fn count(&self) -> usize {
        lock(&self.room).listeners.len()
    }

    /// What Android plays now, before the volume of this computer. Never waits for a program.
    pub fn give(&self, rate: u32, frames: &[Frame]) {
        let mut room = lock(&self.room);
        if room.listeners.is_empty() {
            return;
        }
        for block in room.blocks.push(rate, frames, monotonic_us()) {
            let block: Arc<[u8]> = block.into();
            for listener in &room.listeners {
                listener.give(block.clone());
            }
        }
    }

    fn add(self: &Arc<Self>, mut reader: PipeReader, mut writer: PipeWriter) -> io::Result<()> {
        let one = Arc::new(Listener::default());
        {
            let mut room = lock(&self.room);
            if room.listeners.len() >= LISTENERS {
                return Ok(()); // closes the connection
            }
            if room.listeners.is_empty() {
                room.blocks = Blocks::default();
            }
            room.listeners.push(one.clone());
        }
        // Nothing is to be read; the end of the reading is how a program is seen to go while nothing plays.
        let left = one.clone();
        let watches = move || {
            let mut ignored = [0; 64];
            while reader.read(&mut ignored).is_ok_and(|bytes| bytes > 0) {}
            left.leave();
        };
        let (all, own) = (self.clone(), one.clone());
        let writes = move || {
            while let Some(block) = own.next() {
                if writer.write_all(&block).is_err() {
                    break;
                }
            }
            all.remove(&own);
            writer.close();
        };
        let spawn = |name: &str, run: Box<dyn FnOnce() + Send>| {
            thread::Builder::new().name(name.into()).spawn(run)
        };
        let started = spawn("sound-listener", Box::new(writes))
            .and_then(|_| spawn("sound-listener-end", Box::new(watches)));
        started.map(|_| ()).inspect_err(|_| {
            one.leave();
            self.remove(&one);
        })
    }

    fn remove(&self, one: &Arc<Listener>) {
        lock(&self.room)
            .listeners
            .retain(|listener| !Arc::ptr_eq(listener, one));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listener_that_does_not_read_loses_the_oldest() {
        let listener = Listener::default();
        for n in 0..WAITING as u8 + 5 {
            listener.give(Arc::from([n]));
        }
        assert_eq!(listener.next().as_deref(), Some(&[5][..]));
        assert_eq!(lock(&listener.waiting).blocks.len(), WAITING - 1);
        listener.leave();
        assert!(listener.next().is_none());
    }
}
