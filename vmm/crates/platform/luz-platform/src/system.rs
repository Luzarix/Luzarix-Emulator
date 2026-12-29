// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the computer is, for a diagnostic bundle: the build of the system and the processor, as the system records them.

/// The system's build (`26200.7171`); `None` where it is not read.
pub fn build() -> Option<String> {
    sys::build()
}

/// The processor's name as it gives it.
pub fn processor() -> Option<String> {
    sys::processor()
}

#[cfg(windows)]
mod sys {
    use crate::registry::{local_machine_dword, local_machine_string};

    const WINDOWS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    const PROCESSOR: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";

    pub(super) fn build() -> Option<String> {
        let build = local_machine_string(WINDOWS, "CurrentBuildNumber").ok()??;
        let revision = local_machine_dword(WINDOWS, "UBR").ok().flatten();
        Some(match revision {
            Some(revision) => format!("{build}.{revision}"),
            None => build,
        })
    }

    pub(super) fn processor() -> Option<String> {
        let name = local_machine_string(PROCESSOR, "ProcessorNameString").ok()??;
        Some(name.trim().to_string())
    }
}

#[cfg(not(windows))]
mod sys {
    pub(super) fn build() -> Option<String> {
        None
    }

    pub(super) fn processor() -> Option<String> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn this_computer_has_a_build_and_a_processor() {
        let build = super::build().unwrap();
        assert!(build.split('.').all(|part| part.parse::<u32>().is_ok()));
        assert!(super::processor().is_some_and(|name| name.len() > 3));
    }
}
