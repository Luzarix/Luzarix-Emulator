// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Devices whose files a call works on: meanwhile nothing starts, replaces or deletes them.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use luz_api::protocol::ErrorKind;

use crate::service::{Failure, fail};

#[derive(Default)]
pub struct Holds(Arc<Mutex<HashSet<String>>>);

/// One device held; given back when dropped.
pub struct Hold {
    held: Arc<Mutex<HashSet<String>>>,
    id: String,
}

impl Holds {
    /// The device `id` for this call alone; `busy` while another has it.
    pub fn take(&self, id: &str) -> Result<Hold, Failure> {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !held.insert(id.into()) {
            let message = "another call works on the device's files; try again when it is done";
            return Err(fail(ErrorKind::Busy, message));
        }
        Ok(Hold {
            held: self.0.clone(),
            id: id.into(),
        })
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_held_by_one_call_at_a_time() {
        let holds = Holds::default();
        let first = holds.take("a").ok().unwrap();
        assert!(holds.take("a").is_err());
        assert!(holds.take("b").is_ok(), "another device");
        drop(first);
        assert!(holds.take("a").is_ok());
    }
}
