// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `tokens.json` as it is read and written.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use luz_api::types::access::Rights;
use serde::{Deserialize, Serialize};

use crate::remote::Grant;

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Kept {
    pub(super) name: String,
    pub(super) sha256: String,
    pub(super) created_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) last_used_at_ms: Option<u64>,
    /// Absent: a token from before there were levels, `manage`. Kept as a text: what a later service wrote stays as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) rights: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) devices: Option<Vec<String>>,
}

impl Kept {
    /// What the token allows; `None`: not a level this service knows, or not with a list of devices. Then nobody gets in.
    pub(super) fn grant(&self) -> Option<Grant> {
        let rights = match &self.rights {
            None => Rights::Manage,
            Some(name) => serde_json::from_value(name.as_str().into()).ok()?,
        };
        let devices = self.devices.clone();
        (devices.is_none() || rights < Rights::Manage).then_some(Grant { rights, devices })
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct TokenFile {
    pub(super) tokens: Vec<Kept>,
}

pub(super) struct Token {
    pub(super) kept: Kept,
    pub(super) digest: [u8; 32],
}

pub(super) fn read(path: &Path) -> Result<Vec<Token>, String> {
    let shown = |why: String| format!("{}: {why}", path.display());
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(shown(error.to_string())),
    };
    let file: TokenFile = serde_json::from_str(&text).map_err(|e| shown(e.to_string()))?;
    let token = |kept: Kept| {
        let digest = digest_of(&kept.sha256).ok_or_else(|| shown("a damaged entry".into()))?;
        Ok(Token { kept, digest })
    };
    file.tokens.into_iter().map(token).collect()
}

fn digest_of(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut digest = [0u8; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * index..2 * index + 2], 16).ok()?;
    }
    Some(digest)
}
