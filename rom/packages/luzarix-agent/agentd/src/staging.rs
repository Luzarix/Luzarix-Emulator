// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the transfers into the device share (ADR 0032): the parts' encoding, the free space of `/data`, names, and
//! dropping a transfer the host stopped feeding.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::Value;

use crate::ops::Outcome;

/// Bytes of one part, at most.
pub const PART_LIMIT: usize = 256 * 1024;
/// A transfer without a part for this long is abandoned.
pub const IDLE: Duration = Duration::from_secs(60);
const REAP_EVERY: Duration = Duration::from_secs(5);
/// Above this nothing is taken: more than any device's `/data` in use today.
const SIZE_LIMIT: u64 = 1 << 40;

/// Drops what a stopped agent or device left as soon as Android has booted, and from then on what nobody feeds.
pub fn start_reaper() {
    std::thread::spawn(|| {
        let mut cleared = false;
        loop {
            std::thread::sleep(REAP_EVERY);
            if !cleared && crate::ops::booted() {
                crate::package_install::clear();
                crate::file_put::clear();
                cleared = true;
            }
            crate::package_install::reap();
            crate::file_put::reap();
            crate::trace::reap();
        }
    });
}

pub fn next_session() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub fn invalid(message: impl Into<String>) -> (&'static str, String) {
    ("invalid_params", message.into())
}

pub fn number(params: &Value, name: &str) -> Result<u64, (&'static str, String)> {
    params.get(name).and_then(Value::as_u64).ok_or_else(|| invalid(format!("{name} must be an integer")))
}

/// The `size` of a transfer or of one of its files.
pub fn size(params: &Value) -> Result<u64, (&'static str, String)> {
    let size = number(params, "size")?;
    if size > SIZE_LIMIT {
        return Err(invalid("size is too large"));
    }
    Ok(size)
}

/// The bytes of `data`.
pub fn part(params: &Value) -> Result<Vec<u8>, (&'static str, String)> {
    let text = crate::ops::text(params, "data")?;
    if text.len() > PART_LIMIT.div_ceil(3) * 4 {
        return Err(invalid("data is longer than a part"));
    }
    decode(text.as_bytes()).filter(|bytes| !bytes.is_empty() && bytes.len() <= PART_LIMIT)
        .ok_or_else(|| invalid("data is not base64"))
}

/// Standard base64 with padding (RFC 4648).
fn decode(text: &[u8]) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let groups = text.len() / 4;
    for (index, group) in text.chunks(4).enumerate() {
        let padding = group.iter().rev().take_while(|&&c| c == b'=').count();
        if padding > 2 || (padding > 0 && index + 1 != groups) {
            return None;
        }
        let mut triple = 0u32;
        for &c in &group[..4 - padding] {
            let value = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            triple = (triple << 6) | u32::from(value);
        }
        triple <<= 6 * padding as u32;
        out.extend_from_slice(&triple.to_be_bytes()[1..4 - padding]);
    }
    Some(out)
}

/// Refuses a transfer of `size` bytes that would leave `/data` (or `folder`'s filesystem) with less than `spare`.
pub fn room(folder: &std::path::Path, size: u64, spare: u64) -> Outcome {
    let free = free_bytes(folder).map_err(|e| ("internal_error", e.to_string()))?;
    if free < size.saturating_add(spare) {
        return Err(("no_space", format!("not enough space on the device: {free} bytes free, {size} needed")));
    }
    Ok(Value::Null)
}

fn free_bytes(folder: &std::path::Path) -> std::io::Result<u64> {
    let path = std::ffi::CString::new(folder.as_os_str().as_encoded_bytes())?;
    // SAFETY: a zeroed statvfs is a valid buffer, and both pointers outlive the call.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parts_are_read_from_base64() {
        for (encoded, plain) in [("Zg==", "f"), ("Zm8=", "fo"), ("Zm9v", "foo"), ("Zm9vYmFy", "foobar")] {
            assert_eq!(part(&json!({"data": encoded})).unwrap(), plain.as_bytes());
        }
        for bad in ["", "Zg", "Z===", "Zg==Zm9v", "Zm 9", "****"] {
            assert_eq!(part(&json!({"data": bad})).unwrap_err().0, "invalid_params", "{bad}");
        }
        let long = "AAAA".repeat(PART_LIMIT);
        assert_eq!(part(&json!({"data": long})).unwrap_err().0, "invalid_params");
    }

    #[test]
    fn too_much_is_no_space() {
        assert_eq!(room(std::path::Path::new("/"), 1 << 62, 0).unwrap_err().0, "no_space");
        assert!(room(std::path::Path::new("/"), 0, 0).is_ok());
    }
}
