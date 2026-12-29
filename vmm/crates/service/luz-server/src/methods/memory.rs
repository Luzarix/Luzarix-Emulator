// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Whether the computer can give a device its memory. Without this a start fails in the middle, with a code of Windows.

use luz_api::protocol::ErrorKind;
use luz_config::config::DeviceConfig;
use luz_platform::usage::host_memory;

use crate::service::{Failure, fail};

const MIB: u64 = 1 << 20;

/// Refuses a device whose memory the system does not promise now. What Android really uses is less, so a computer may
/// run more devices than fit into its free memory: only what cannot start at all is refused.
pub(super) fn check(config: &DeviceConfig) -> Result<(), Failure> {
    let needed = needed_mib(config);
    if can_promise(needed) {
        return Ok(());
    }
    let free = host_memory().map_or(0, |memory| memory.available_bytes / MIB);
    Err(fail(ErrorKind::Resource, refusal(needed, free)).with_detail("config.memory"))
}

fn refusal(needed: u64, free: u64) -> String {
    format!(
        "not enough free memory: the device needs {needed} MiB, {free} MiB are free; close other programs or devices, \
         or give the device less memory"
    )
}

fn needed_mib(config: &DeviceConfig) -> u64 {
    let own = config.memory.as_ref().and_then(|memory| memory.size_mib);
    own.unwrap_or(config.profile.defaults().memory_mib).into()
}

/// Asks the system for the memory and gives it back at once, untouched. Windows counts it against memory and paging
/// file together, as it does for the device, and makes the file larger when it may; free memory alone says neither.
fn can_promise(mib: u64) -> bool {
    let bytes = usize::try_from(mib.saturating_mul(MIB)).unwrap_or(usize::MAX);
    let mut memory = Vec::<u8>::new();
    let given = memory.try_reserve_exact(bytes).is_ok();
    // Memory nobody looks at is never asked for in an optimised build.
    std::hint::black_box(memory.as_ptr());
    given
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configuration_or_its_profile_says_how_much() {
        let config = |more: &str| -> DeviceConfig {
            let text =
                format!(r#"{{"luz_config":"1.4","profile":"testing","image":{{"id":"a"}}{more}}}"#);
            serde_json::from_str(&text).unwrap()
        };
        assert_eq!(needed_mib(&config("")), 4096);
        assert_eq!(needed_mib(&config(r#","memory":{"size_mib":1024}"#)), 1024);
    }

    #[test]
    fn only_what_no_computer_has_is_refused_here() {
        assert!(can_promise(16));
        assert!(!can_promise(u64::MAX / MIB));
        let text = refusal(65536, 7000);
        assert!(
            text.contains("needs 65536 MiB, 7000 MiB are free"),
            "{text}"
        );
    }
}
