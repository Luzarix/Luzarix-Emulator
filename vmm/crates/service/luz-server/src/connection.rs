// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One client on the user's own pipe: JSON lines in, answers and events out (`docs/api.md`, "Transport").

use std::io::Write;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use luz_api::transport::MAX_MESSAGE_BYTES;
use luz_platform::lines::{Line, LineReader};
use luz_platform::pipe::{PipeStream, PipeWriter};

use crate::outbox::{Outbox, Outgoing};
use crate::service::Service;
use crate::session::Peer;

/// Serves `stream` until the client goes.
pub fn serve(service: &Arc<Service>, stream: PipeStream) {
    let Ok((reader, writer)) = stream.split() else {
        return;
    };
    let (sender, lines) = mpsc::channel();
    let writing = thread::spawn(move || write_loop(writer, &lines));
    let mut peer = Peer::open(service, Outbox::local(sender), None);
    let mut input = LineReader::new(reader, MAX_MESSAGE_BYTES);
    while let Ok(Some(line)) = input.next_line() {
        match line {
            Line::TooLong(_) => peer.too_large(),
            Line::Message(line) => match std::str::from_utf8(&line) {
                Ok(text) => peer.handle(text.trim_end()),
                Err(_) => break,
            },
        }
    }
    drop(peer);
    let _ = writing.join();
}

fn write_loop(mut writer: PipeWriter, lines: &Receiver<Outgoing>) {
    for item in lines {
        if let Outgoing::Line(line) = item
            && writer.write_all(line.as_bytes()).is_err()
        {
            break;
        }
    }
    writer.close();
}
