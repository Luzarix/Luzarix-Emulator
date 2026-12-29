// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the service keeps of `images.import` (ADR 0013, ADR 0047): the turn of the one that runs, and the installed image
//! it reads.

use std::sync::{Mutex, MutexGuard, PoisonError};

use luz_api::protocol::ErrorKind;

use crate::service::{Failure, fail};

/// The service's imports.
#[derive(Default)]
pub struct Imports {
    /// One at a time: it copies gigabytes.
    turn: Mutex<()>,
    /// The base of the running import: its files are read until the import ends.
    base: Mutex<Option<String>>,
}

/// Keeps the base installed as it is while this lives.
pub(crate) struct Reading<'a>(&'a Imports);

impl Imports {
    /// Waits until the import before this one has ended.
    pub(crate) fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn base(&self) -> MutexGuard<'_, Option<String>> {
        self.base.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says that the running import reads `image`.
    pub(crate) fn reading(&self, image: &str) -> Reading<'_> {
        *self.base() = Some(image.into());
        Reading(self)
    }

    /// Fails with `busy` while an import reads `image`.
    pub(crate) fn check_free(&self, image: &str) -> Result<(), Failure> {
        if self.base().as_deref() != Some(image) {
            return Ok(());
        }
        let message = format!("an image is being made of `{image}`");
        Err(fail(ErrorKind::Busy, message))
    }
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        *self.0.base() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_is_busy_while_it_is_read_and_only_in_its_service() {
        let (one, other) = (Imports::default(), Imports::default());
        let reading = one.reading("base");
        assert!(one.check_free("base").is_err());
        assert!(one.check_free("another").is_ok());
        assert!(other.check_free("base").is_ok());
        drop(reading);
        assert!(one.check_free("base").is_ok());
    }
}
