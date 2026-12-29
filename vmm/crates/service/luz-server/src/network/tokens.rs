// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The tokens of clients over the network (ADR 0031): `<data>/access/tokens.json` with their names and SHA-256, never the
//! tokens, and what each allows (ADR 0044). Removing one ends the connections that signed in with it.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use luz_api::protocol::ErrorKind;
use luz_api::types::access::{Rights, TokenAdded, TokenInfo, TokenName, TokenRequest};
use luz_library::ids::now_ms;
use luz_platform::file::write_private;
use sha2::{Digest, Sha256};
use subtle::{ConditionallySelectable, ConstantTimeEq};

use self::file::{Kept, Token, TokenFile, read};
use crate::outbox::Link;
use crate::remote::{Grant, hex};
use crate::service::{Failure, fail};

mod file;
#[cfg(test)]
mod tests;

/// Folder of the tokens and of the service's own certificate, in the data folder.
pub(super) const FOLDER: &str = "access";
const FILE: &str = "tokens.json";
const START: &str = "luz_";
const MAX_TOKENS: usize = 64;
const MAX_DEVICES: usize = 256;

struct State {
    tokens: Vec<Token>,
    /// Why the file cannot be read: nobody signs in and nothing is written over it.
    damaged: Option<String>,
    /// Signed-in connections with the digest of their token.
    live: Vec<([u8; 32], Arc<Link>)>,
}

pub struct Tokens {
    folder: PathBuf,
    state: Mutex<State>,
}

/// A connection that signed in; counted until dropped.
pub(super) struct SignedIn {
    pub(super) name: String,
    pub(super) digest: [u8; 32],
    pub(super) grant: Grant,
    link: Arc<Link>,
    tokens: Arc<Tokens>,
}

impl Drop for SignedIn {
    fn drop(&mut self) {
        let mut state = self.tokens.lock();
        state
            .live
            .retain(|(_, link)| !Arc::ptr_eq(link, &self.link));
    }
}

impl Tokens {
    pub(crate) fn load(data_dir: &Path) -> Arc<Tokens> {
        let folder = data_dir.join(FOLDER);
        let (tokens, damaged) = match read(&folder.join(FILE)) {
            Ok(tokens) => (tokens, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        Arc::new(Tokens {
            folder,
            state: Mutex::new(State {
                tokens,
                damaged,
                live: Vec::new(),
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the tokens could be read.
    pub(super) fn check(&self) -> Result<(), String> {
        self.lock().damaged.clone().map_or(Ok(()), Err)
    }

    /// Every token by name.
    pub(crate) fn list(&self) -> Vec<TokenInfo> {
        let state = self.lock();
        let mut tokens: Vec<TokenInfo> = state
            .tokens
            .iter()
            .map(|token| TokenInfo {
                name: TokenName(token.kept.name.clone()),
                created_at_ms: token.kept.created_at_ms,
                rights: token.kept.grant().map(|grant| grant.rights),
                devices: token.kept.devices.clone(),
                last_used_at_ms: token.kept.last_used_at_ms,
                connections: state
                    .live
                    .iter()
                    .filter(|(digest, _)| *digest == token.digest)
                    .count() as u32,
            })
            .collect();
        tokens.sort_by(|a, b| a.name.0.cmp(&b.name.0));
        tokens
    }

    /// Makes a token; the devices it names were looked up by the caller.
    pub(crate) fn add(&self, asked: &TokenRequest) -> Result<TokenAdded, Failure> {
        let name = asked.name.0.as_str();
        check_name(name)?;
        let Grant { rights, devices } = asked_grant(asked)?;
        let mut state = self.lock();
        if let Some(damaged) = &state.damaged {
            return Err(fail(ErrorKind::Resource, damaged.clone()));
        }
        if state
            .tokens
            .iter()
            .any(|t| t.kept.name.eq_ignore_ascii_case(name))
        {
            return Err(fail(ErrorKind::Conflict, "a token has this name").with_detail(name));
        }
        if state.tokens.len() >= MAX_TOKENS {
            let message = format!("at most {MAX_TOKENS} tokens: remove one first");
            return Err(fail(ErrorKind::Resource, message));
        }
        let mut random = [0u8; 32];
        getrandom::fill(&mut random).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
        let token = format!("{START}{}", hex(&random));
        let digest: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        let created_at_ms = now_ms();
        state.tokens.push(Token {
            kept: Kept {
                name: name.into(),
                sha256: hex(&digest),
                created_at_ms,
                last_used_at_ms: None,
                rights: Some(rights.name().into()),
                devices: devices.clone(),
            },
            digest,
        });
        if let Err(error) = self.save(&state) {
            state.tokens.pop();
            return Err(fail(ErrorKind::Resource, error.to_string()));
        }
        Ok(TokenAdded {
            name: TokenName(name.into()),
            token,
            created_at_ms,
            rights,
            devices,
        })
    }

    pub(crate) fn remove(&self, name: &str) -> Result<(), Failure> {
        let mut state = self.lock();
        let at = state
            .tokens
            .iter()
            .position(|token| token.kept.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| fail(ErrorKind::NotFound, format!("no token `{name}`")))?;
        let token = state.tokens.remove(at);
        for (_, link) in state.live.iter().filter(|(d, _)| *d == token.digest) {
            link.end();
        }
        self.save(&state).map_err(|error| {
            let message = "the token no longer works, but it could not be deleted from the disk and \
                           would work again after a restart of the service";
            fail(ErrorKind::Resource, message).with_detail(error.to_string())
        })
    }

    /// Signs `link` in with `token`, compared with every kept one in constant time. Checked and noted in one step, so
    /// a token that is being removed leaves no connection behind.
    pub(super) fn sign_in(self: &Arc<Self>, token: &str, link: &Arc<Link>) -> Option<SignedIn> {
        let digest: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        let mut state = self.lock();
        let mut found = u32::MAX;
        for (index, kept) in state.tokens.iter().enumerate() {
            let equal = kept.digest.ct_eq(&digest);
            found = u32::conditional_select(&found, &(index as u32), equal);
        }
        let token = state.tokens.get_mut(found as usize)?;
        let grant = token.kept.grant()?;
        token.kept.last_used_at_ms = Some(now_ms());
        let name = token.kept.name.clone();
        state.live.push((digest, link.clone()));
        // For people only: nothing depends on it.
        let _ = self.save(&state);
        Some(SignedIn {
            name,
            digest,
            grant,
            link: link.clone(),
            tokens: self.clone(),
        })
    }

    fn save(&self, state: &State) -> io::Result<()> {
        let tokens = state
            .tokens
            .iter()
            .map(|token| token.kept.clone())
            .collect();
        let text = serde_json::to_string_pretty(&TokenFile { tokens })?;
        write_private(&self.folder, FILE, text.as_bytes())
    }
}

/// What `access.add` asks for, each device once.
fn asked_grant(asked: &TokenRequest) -> Result<Grant, Failure> {
    let wrong =
        |message: String| Err(fail(ErrorKind::InvalidParams, message).with_detail("devices"));
    let rights = asked.rights.unwrap_or(Rights::Manage);
    let Some(devices) = &asked.devices else {
        return Ok(Grant {
            rights,
            devices: None,
        });
    };
    if rights == Rights::Manage {
        let message = "a token for some devices has the `rights` `view` or `control`: `manage` creates and \
                       deletes devices, which is about all of them";
        return wrong(message.into());
    }
    if devices.is_empty() || devices.len() > MAX_DEVICES {
        return wrong(format!(
            "name 1 to {MAX_DEVICES} devices, or leave `devices` out for all"
        ));
    }
    let mut once = devices.clone();
    once.sort_unstable();
    once.dedup();
    Ok(Grant {
        rights,
        devices: Some(once),
    })
}

/// 1–64 of `A-Z a-z 0-9 . _ -`, a letter or digit first: the name goes into logs and command lines.
fn check_name(name: &str) -> Result<(), Failure> {
    let ok = name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if ok {
        return Ok(());
    }
    let message = "a token's name has 1–64 letters, digits, `.`, `_` or `-`";
    Err(fail(ErrorKind::InvalidParams, message).with_detail("name"))
}
