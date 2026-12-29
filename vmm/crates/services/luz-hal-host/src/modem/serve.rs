// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The channels of the RIL on `\\.\pipe\<guid>\vsock-9600`. The RIL opens several at boot; the listener keeps
//! a free pipe instance while a client is set up. The first channel gets the unsolicited lines.

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use luz_platform::pipe::PipeListener;

use super::{Modem, PORT, Radio, frame, locked};
use crate::wire::spawn;

const TICK: Duration = Duration::from_millis(100);
const LINE_LIMIT: usize = 64 * 1024;

static CHANNEL: AtomicU64 = AtomicU64::new(1);

/// Runs the modem's clock until the modem is dropped.
fn clock(modem: &Weak<Modem>) {
    while let Some(modem) = modem.upgrade() {
        modem.tick(Instant::now());
        drop(modem);
        thread::sleep(TICK);
    }
}

impl Modem {
    /// Creates the board's pipe and serves it on threads of its own (`modem`, `modem-timers`).
    pub fn serve(self: &Arc<Modem>, guid: &str) -> io::Result<()> {
        let mut listener = PipeListener::bind(&format!(r"\\.\pipe\{guid}\vsock-{PORT}"))?;
        let weak = Arc::downgrade(self);
        spawn("modem-timers", move || clock(&weak))?;
        let modem = Arc::clone(self);
        spawn("modem", move || {
            loop {
                let Ok(stream) = listener.accept() else {
                    thread::sleep(Duration::from_secs(1));
                    continue;
                };
                let modem = Arc::clone(&modem);
                let _ = spawn("modem-client", move || {
                    if let Ok((reader, writer)) = stream.split() {
                        modem.client(reader, Box::new(writer));
                    }
                });
            }
        })?;
        Ok(())
    }

    /// Makes `writer` the unsolicited channel when there is none yet; returns it back otherwise.
    pub(crate) fn attach(
        &self,
        id: u64,
        writer: Box<dyn Write + Send>,
    ) -> Option<Box<dyn Write + Send>> {
        {
            let mut radio = locked(&self.radio);
            if radio.is_some() {
                return Some(writer);
            }
            *radio = Some(Radio { id, writer });
        }
        self.with(|state| {
            state.connected = true;
            let card = if state.sim_inserted {
                ""
            } else {
                " (no SIM card)"
            };
            (state.log)(&format!("modem: RIL connected{card}"));
            if state.sim_inserted {
                let time = state.network_time(SystemTime::now());
                state.outbox.push_back(vec![time]);
            }
        });
        None
    }

    fn detach(&self, id: u64) {
        let mine = {
            let mut radio = locked(&self.radio);
            let mine = radio.as_ref().is_some_and(|r| r.id == id);
            if mine {
                *radio = None;
            }
            mine
        };
        if mine {
            self.with(|state| state.connected = false);
        }
    }

    fn reply(&self, id: u64, own: &mut Option<Box<dyn Write + Send>>, lines: &[String]) {
        let data = frame(lines);
        if let Some(writer) = own {
            let _ = writer.write_all(&data);
        } else if let Some(radio) = locked(&self.radio).as_mut().filter(|r| r.id == id) {
            let _ = radio.writer.write_all(&data);
        }
    }

    /// Serves one channel until it ends.
    pub(crate) fn client(&self, mut reader: impl Read, writer: Box<dyn Write + Send>) {
        let id = CHANNEL.fetch_add(1, Ordering::Relaxed);
        let mut own = self.attach(id, writer);
        let mut pending = String::new();
        let mut data = Vec::new();
        let mut buffer = [0u8; 4096];
        while let Ok(count @ 1..) = reader.read(&mut buffer) {
            data.extend_from_slice(&buffer[..count]);
            while let Some(end) = data.iter().position(|&b| b == b'\r') {
                let raw: Vec<u8> = data.drain(..=end).collect();
                let command = String::from_utf8_lossy(&raw[..end]).trim().to_string();
                if command.is_empty() {
                    continue;
                }
                let answer = self.process(&mut pending, &command);
                self.note(">", std::slice::from_ref(&command));
                self.note("<", &answer);
                self.reply(id, &mut own, &answer);
            }
            if data.len() > LINE_LIMIT {
                data.clear();
            }
        }
        self.detach(id);
    }
}
