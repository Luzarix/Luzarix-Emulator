// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Which token started a device: below `manage` a client may stop only what its own token started (ADR 0044). The name a
//! client gives itself would not do, it says whatever it likes. Known while the service runs: after its restart such a
//! device is stopped with `manage` or on this computer.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Default)]
pub(crate) struct Starters {
    /// Device id → the SHA-256 of the token.
    tokens: Mutex<HashMap<String, [u8; 32]>>,
}

impl Starters {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, [u8; 32]>> {
        self.tokens.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The device was started with `token`; `None`: from this computer.
    pub(crate) fn started(&self, device: &str, token: Option<[u8; 32]>) {
        match token {
            Some(token) => self.lock().insert(device.into(), token),
            None => self.lock().remove(device),
        };
    }

    pub(crate) fn is(&self, device: &str, token: &[u8; 32]) -> bool {
        self.lock().get(device) == Some(token)
    }
}
