// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The host processor's share of processes: the device runtime raises its own (the guest's HALs wait on deadlines),
//! and gives the VM of an idle device less (ADR 0030).

use std::io;

/// How much of the processor the host's scheduler gives a process, least first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProcessorShare {
    /// After the user's programs, at a low clock and on the efficient cores where the host has them (Windows:
    /// below-normal priority and EcoQoS; macOS: a background class).
    Economy,
    /// After the user's programs (Windows: below-normal priority; macOS: a utility class).
    Reduced,
    /// As the process was started.
    Usual,
}

impl ProcessorShare {
    pub fn name(self) -> &'static str {
        match self {
            Self::Economy => "economy",
            Self::Reduced => "reduced",
            Self::Usual => "usual",
        }
    }
}

/// Who changes the share of other processes; a fake in the tests of what decides it.
pub trait ProcessShares: Send + Sync {
    /// Gives `share` to the processes `roots` and to everything they started. Goes on after a process that refuses,
    /// and reports the first refusal; a process that ended is no error.
    fn give(&self, roots: &[u32], share: ProcessorShare) -> io::Result<()>;
}

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{HostShares, raise_above_normal};

#[cfg(not(windows))]
pub use other::{HostShares, raise_above_normal};

#[cfg(not(windows))]
mod other {
    use super::{ProcessShares, ProcessorShare, io};

    fn unsupported() -> io::Error {
        let message = "process priority is not supported on this system";
        io::Error::new(io::ErrorKind::Unsupported, message)
    }

    /// Raises this process to the above-normal priority class.
    pub fn raise_above_normal() -> io::Result<()> {
        Err(unsupported())
    }

    /// The host's processes; macOS sets the QoS classes of the runtime's own threads (phase C).
    #[derive(Default)]
    pub struct HostShares(());

    impl ProcessShares for HostShares {
        fn give(&self, _roots: &[u32], _share: ProcessorShare) -> io::Result<()> {
            Err(unsupported())
        }
    }
}
