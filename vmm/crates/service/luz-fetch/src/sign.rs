// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Signatures of catalogs and manifests (ADR 0028): minisign, Ed25519. The project's release key is compiled in;
//! the setting `download.trusted_keys` adds keys (development, a private mirror).

use minisign_verify::{PublicKey, Signature};

use crate::error::{FetchError, Result};

/// The project's release public keys (the base64 line of a minisign public key file). The private half never leaves
/// the owner's Secrets vault (project `luzarix-emulator`) and its key file. A new key is added here, in a published
/// program, before anything is signed with it.
pub const PROJECT_KEYS: &[&str] = &["RWR8IkKKqrUezeVj+fGiVo1WJwAH/ieU/7CBSeza53chtZ3K6ft5f4oN"];

/// The keys a document may be signed with.
pub struct Keys {
    keys: Vec<PublicKey>,
}

impl Keys {
    /// The project's keys and `extra` (base64 lines of minisign public keys); a key that does not decode is an error.
    pub fn with(extra: &[String]) -> Result<Keys> {
        let mut keys = Vec::new();
        for text in PROJECT_KEYS
            .iter()
            .copied()
            .chain(extra.iter().map(String::as_str))
        {
            let key = PublicKey::from_base64(key_line(text)).map_err(|e| {
                FetchError::format("download.trusted_keys", format!("not a minisign key: {e}"))
            })?;
            keys.push(key);
        }
        Ok(Keys { keys })
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Whether one of the keys signed `document` (`signature` is the text of its `.minisig`).
    pub fn verify(&self, url: &str, document: &[u8], signature: &[u8]) -> Result<()> {
        if self.keys.is_empty() {
            return Err(FetchError::signature(url, "no trusted key is configured"));
        }
        let text = std::str::from_utf8(signature)
            .map_err(|_| FetchError::signature(url, "the signature is not text"))?;
        let signature = Signature::decode(text)
            .map_err(|e| FetchError::signature(url, format!("not a minisign signature: {e}")))?;
        let signed = self
            .keys
            .iter()
            .any(|key| key.verify(document, &signature, true).is_ok());
        if signed {
            Ok(())
        } else {
            Err(FetchError::signature(
                url,
                "the signature is not of a trusted key",
            ))
        }
    }
}

/// A public key as a whole minisign file or just its base64 line.
fn key_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty() && !line.starts_with("untrusted comment:"))
        .unwrap_or("")
}
