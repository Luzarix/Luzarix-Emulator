// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Hosts whose build has no TLS yet (ADR 0031, "Libraries"): the service refuses to listen where TLS is needed.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

/// Never made: `load` fails.
pub(super) struct Config {
    pub(super) fingerprint: String,
    pub(super) own_file: Option<String>,
}

impl Config {
    pub(super) fn load(
        _named: Option<&(PathBuf, PathBuf)>,
        _folder: &Path,
        _listen: &SocketAddr,
        _hosts: &[String],
    ) -> Result<Config, String> {
        Err("this build has no TLS yet: only a loopback address without `network.tls`".into())
    }
}

pub(super) struct Tls;

impl Tls {
    pub(super) fn new(_config: &Config) -> Option<Tls> {
        None
    }

    pub(super) fn open(&mut self, _wire: &[u8], _plain: &mut Vec<u8>) -> bool {
        false
    }

    pub(super) fn seal(&mut self, _plain: &[u8]) -> Vec<u8> {
        Vec::new()
    }

    pub(super) fn close(&mut self) {}
}
