// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Host authentication: HMAC-SHA256 of a fresh nonce with the per-instance key.

use std::fs::File;
use std::io::{self, Read};

use hmac::{Hmac, Mac};
use sha2::Sha256;

pub fn nonce() -> io::Result<[u8; 16]> {
    let mut nonce = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut nonce)?;
    Ok(nonce)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect()
}

/// Constant-time check of `tag_hex` against HMAC-SHA256(key, nonce).
pub fn verify(key: &[u8], nonce: &[u8], tag_hex: &str) -> bool {
    let Some(tag) = unhex(tag_hex) else { return false };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else { return false };
    mac.update(nonce);
    mac.verify_slice(&tag).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_only_the_right_tag() {
        let key = [7u8; 32];
        let nonce = [1u8; 16];
        let mut mac = Hmac::<Sha256>::new_from_slice(&key).unwrap();
        mac.update(&nonce);
        let tag = hex(&mac.finalize().into_bytes());
        assert!(verify(&key, &nonce, &tag));
        assert!(!verify(&key, &[2u8; 16], &tag));
        assert!(!verify(&[8u8; 32], &nonce, &tag));
        assert!(!verify(&key, &nonce, "zz"));
        assert!(!verify(&key, &nonce, ""));
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(unhex(&hex(&[0, 15, 255])).unwrap(), vec![0, 15, 255]);
        assert!(unhex("abc").is_none());
    }
}
