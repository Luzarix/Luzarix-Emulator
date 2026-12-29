// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Hosts without named pipes yet (macOS gets Unix sockets in phase C): every call fails with `Unsupported`.

use std::io;
use std::time::Duration;

fn unsupported<T>() -> io::Result<T> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "local endpoints are not implemented on this host yet",
    ))
}

pub(super) struct Listener;

impl Listener {
    pub(super) fn bind(_name: &str) -> io::Result<Listener> {
        unsupported()
    }

    pub(super) fn accept(&mut self) -> io::Result<Stream> {
        unsupported()
    }
}

pub(super) struct Stream;

impl Stream {
    pub(super) fn connect(_name: &str, _timeout: Duration) -> io::Result<Stream> {
        unsupported()
    }

    pub(super) fn split(self) -> io::Result<(Half, Half)> {
        unsupported()
    }
}

pub(super) struct Half;

impl Half {
    pub(super) fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        unsupported()
    }

    pub(super) fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        unsupported()
    }

    pub(super) fn close(&self) {}
}

pub(super) fn current_user_sid() -> io::Result<String> {
    unsupported()
}
