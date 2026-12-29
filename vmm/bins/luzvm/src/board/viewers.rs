// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Who watches the device's screen: the processes registered in its frame ring (`docs/frames.md`), and how many frames it
//! got; read without registering.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};

use luz_frames::layout::{
    AT_CONSUMERS, AT_PUBLISHED, AT_STATE, HEADER_SIZE, MAX_CONSUMERS, STATE_CLOSED,
};
use luz_platform::shared::{SharedSection, process_alive};

/// The registered consumers of the frame ring `name`.
pub struct Viewers {
    name: String,
    ring: Mutex<Option<SharedSection>>,
}

impl Viewers {
    pub fn new(name: String) -> Viewers {
        Viewers {
            name,
            ring: Mutex::new(None),
        }
    }

    /// `ask` with the ring; `None` while there is none (the VM's display has not started).
    fn ring<T>(&self, ask: impl FnOnce(&SharedSection) -> T) -> Option<T> {
        let mut ring = self.ring.lock().unwrap_or_else(PoisonError::into_inner);
        if ring.is_none() {
            *ring = SharedSection::open(&self.name)
                .ok()
                .filter(|section| section.len() >= HEADER_SIZE);
        }
        let section = ring.as_ref()?;
        if section.u32_at(AT_STATE).load(Ordering::Acquire) == STATE_CLOSED {
            // The writer ended or replaced the ring: the next poll opens it by name again.
            *ring = None;
            return None;
        }
        Some(ask(section))
    }

    /// The process ids registered now.
    pub fn pids(&self) -> HashSet<u32> {
        let registered = self.ring(|section| {
            (0..MAX_CONSUMERS)
                .map(|slot| {
                    let entry = section.u64_at(AT_CONSUMERS + 8 * slot);
                    // The process id is in the low 32 bits; the others say what the consumer reads.
                    (entry.load(Ordering::Acquire) & u64::from(u32::MAX)) as u32
                })
                // A consumer that died without unregistering is nobody.
                .filter(|pid| *pid != 0 && process_alive(*pid))
                .collect()
        });
        registered.unwrap_or_default()
    }

    /// The frames the display published so far.
    pub fn frames(&self) -> Option<u64> {
        self.ring(|section| section.u64_at(AT_PUBLISHED).load(Ordering::Acquire))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use luz_frames::{FrameReader, FrameWriter};

    use super::*;

    #[test]
    fn sees_who_registered_in_the_ring_and_a_ring_made_again() {
        let name = format!(r"Local\luzarix-viewers-{}", std::process::id());
        let viewers = Viewers::new(name.clone());
        assert!(viewers.pids().is_empty());
        let writer = FrameWriter::create(&name, 16, 16).unwrap();
        assert!(viewers.pids().is_empty());
        assert_eq!(viewers.frames(), Some(0));
        let mut reader = FrameReader::open(&name).unwrap();
        reader.subscribe().unwrap();
        assert_eq!(viewers.pids(), HashSet::from([std::process::id()]));
        // A dead process's entry is nobody.
        let ring = SharedSection::open(&name).unwrap();
        ring.u64_at(AT_CONSUMERS + 8)
            .store(u64::from(u32::MAX - 3), Ordering::Release);
        assert_eq!(viewers.pids(), HashSet::from([std::process::id()]));
        drop((reader, ring, writer));
        assert!(viewers.pids().is_empty());
        let _writer = FrameWriter::create(&name, 16, 16).unwrap();
        assert!(viewers.pids().is_empty());
    }
}
