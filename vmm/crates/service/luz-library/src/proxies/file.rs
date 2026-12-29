// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `<data>/proxies/proxies.json`: the list as it is read and written, passwords and rotation links sealed for the user.

use std::fs;
use std::io;
use std::path::Path;

use luz_api::types::proxies::ProxyCheck;
use luz_control::protocol::types::net::ProxyKind;
use luz_platform::file::write_private;
use luz_platform::protect::{seal, unseal};
use serde::{Deserialize, Serialize};

const FILE: &str = "proxies.json";
/// A later layout has another number: a service that does not know it leaves the file alone.
const FORMAT: u32 = 1;
const PURPOSE: &str = "luzarix-emulator/proxies";

/// One proxy of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<Sealed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate_url: Option<Sealed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_check: Option<ProxyCheck>,
    /// The check after which the present exit address was first seen (`exits`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_after_ms: Option<u64>,
}

/// A secret as the file holds it: what the system sealed, in hexadecimal digits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Sealed(String);

impl Sealed {
    pub(super) fn of(secret: &str) -> io::Result<Sealed> {
        let sealed = seal(secret.as_bytes(), PURPOSE)?;
        Ok(Sealed(sealed.iter().map(|b| format!("{b:02x}")).collect()))
    }

    /// The secret; `None` for another user, on another computer and for changed bytes.
    pub(super) fn open(&self) -> Option<String> {
        let digits = self.0.as_bytes();
        let digit = |at: usize| char::from(digits[at]).to_digit(16);
        let bytes: Option<Vec<u8>> = (0..digits.len() / 2)
            .map(|at| u8::try_from(digit(2 * at)? * 16 + digit(2 * at + 1)?).ok())
            .collect();
        String::from_utf8(unseal(&bytes?, PURPOSE).ok()?).ok()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProxyFile<List> {
    format: u32,
    proxies: List,
}

/// The kept proxies; a folder without the file has none. Fails with the reason and the path.
pub(super) fn read(folder: &Path) -> Result<Vec<Kept>, String> {
    let path = folder.join(FILE);
    let shown = |why: String| format!("{}: {why}", path.display());
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(shown(error.to_string())),
    };
    #[derive(Deserialize)]
    struct Format {
        format: u32,
    }
    let found: Format = serde_json::from_str(&text).map_err(|e| shown(e.to_string()))?;
    if found.format != FORMAT {
        let why = format!("a later version wrote it (format {})", found.format);
        return Err(shown(why));
    }
    let file: ProxyFile<Vec<Kept>> =
        serde_json::from_str(&text).map_err(|e| shown(e.to_string()))?;
    Ok(file.proxies)
}

pub(super) fn write(folder: &Path, proxies: &[&Kept]) -> io::Result<()> {
    let format = FORMAT;
    let text = serde_json::to_string_pretty(&ProxyFile { format, proxies })?;
    write_private(folder, FILE, text.as_bytes())
}
