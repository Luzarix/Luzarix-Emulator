// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The host's processors (`host.check` `limits`, ADR 0046).

/// The processors of the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Processors {
    /// Logical processors this process may use.
    pub logical: u32,
    /// Those of the fastest class, on a processor that has more than one.
    pub performance: Option<u32>,
}

/// The processors now.
pub fn processors() -> Processors {
    let logical = std::thread::available_parallelism().map_or(1, |count| count.get() as u32);
    Processors {
        logical,
        performance: sys::performance(),
    }
}

/// The processors of the highest efficiency class in the records of `GetSystemCpuSetInformation`; `None` when all are
/// of one class. A record starts with its size and type (0: a processor); its class is the byte at 18.
#[cfg_attr(not(windows), allow(dead_code))]
fn fastest(mut records: &[u8]) -> Option<u32> {
    let mut classes = Vec::new();
    while let Some(head) = records.get(..8) {
        let size = u32::from_le_bytes(head[..4].try_into().ok()?) as usize;
        let record = records.get(..size).filter(|_| size >= 8)?;
        if let (true, Some(class)) = (head[4..8] == [0; 4], record.get(18)) {
            classes.push(*class);
        }
        records = &records[size..];
    }
    let best = classes.iter().copied().max()?;
    let count = classes.iter().filter(|class| **class == best).count();
    (count < classes.len()).then_some(count as u32)
}

#[cfg(windows)]
mod sys {
    use std::ptr;

    use windows_sys::Win32::System::SystemInformation::GetSystemCpuSetInformation;

    pub(super) fn performance() -> Option<u32> {
        let mut needed = 0u32;
        // SAFETY: a null buffer of length 0 only asks for the length; `needed` is writable.
        unsafe {
            GetSystemCpuSetInformation(ptr::null_mut(), 0, &mut needed, ptr::null_mut(), 0);
        }
        // Words, for the alignment of the records.
        let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
        // SAFETY: the buffer holds `needed` bytes, aligned for the record type; `needed` is writable.
        let done = unsafe {
            GetSystemCpuSetInformation(
                buffer.as_mut_ptr().cast(),
                needed,
                &mut needed,
                ptr::null_mut(),
                0,
            )
        };
        if done == 0 {
            return None;
        }
        let bytes: Vec<u8> = buffer.iter().flat_map(|word| word.to_le_bytes()).collect();
        super::fastest(bytes.get(..needed as usize)?)
    }
}

#[cfg(not(windows))]
mod sys {
    pub(super) fn performance() -> Option<u32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(class: u8) -> [u8; 32] {
        let mut record = [0u8; 32];
        record[0] = 32;
        record[18] = class;
        record
    }

    #[test]
    fn only_a_processor_with_two_classes_has_performance_processors() {
        let hybrid = [record(1), record(1), record(0), record(0), record(0)].concat();
        assert_eq!(fastest(&hybrid), Some(2));
        assert_eq!(fastest(&[record(0), record(0)].concat()), None);
        assert_eq!(fastest(&[]), None);
        assert_eq!(fastest(&[0; 32]), None, "a record of no size ends the walk");
        assert!(processors().logical >= 1);
    }
}
