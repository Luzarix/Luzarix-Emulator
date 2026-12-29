// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `root: false` of a device's configuration (ADR 0030): `luzarix-agentd root-off`, run once by init
//! (`luzarix-root.rc`), puts a file that cannot be executed over `su`; `root.state` says whether root is closed, and
//! `adb.trust` gives adbd the host's key, which the host's console cannot write without `su`.

use std::ffi::CStr;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, chown};
use std::path::Path;
use std::ptr;

use serde_json::{Value, json};

use crate::ops::{Outcome, checked, run, text};

const SU: &CStr = c"/system/xbin/su";
const CLOSED: &CStr = c"/product/etc/luzarix/root-off.txt";
const ADB_KEYS: &str = "/data/misc/adb/adb_keys";
const AID_SYSTEM: u32 = 1000;
const AID_SHELL: u32 = 2000;
/// An ADB key is 700 characters of base64 and a name; its beginning tells it from the others.
const KEY_LIMIT: usize = 1024;
const KEY_HEAD: usize = 64;

/// The subcommand: exit status 0 when `su` cannot be executed any more.
pub fn cli() -> i32 {
    // SAFETY: both paths are NUL-terminated and outlive the call; a bind mount takes neither a type nor data.
    let mounted = unsafe { libc::mount(CLOSED.as_ptr(), SU.as_ptr(), ptr::null(), libc::MS_BIND, ptr::null()) };
    if mounted != 0 {
        eprintln!("luzarix-agentd: root-off: {}", io::Error::last_os_error());
        return 1;
    }
    eprintln!("luzarix-agentd: root is switched off");
    0
}

/// `open`: a program or a person can become root now, through `su` or `adb root`.
pub fn state() -> Outcome {
    let su = SU.to_str().unwrap_or_default();
    let su = fs::metadata(su).is_ok_and(|file| file.permissions().mode() & 0o111 != 0);
    let adb = run("/system/bin/getprop", &["ro.boot.luzarix.root"])? != "off";
    Ok(json!({"open": su || adb, "su": su, "adb": adb}))
}

/// Adds the host's public key to the ones adbd accepts, once.
pub fn trust(params: &Value) -> Outcome {
    let key = text(params, "key")?;
    let (code, name) = key.split_once(' ').unwrap_or((key, "host"));
    let base64 = |c: char| c.is_ascii_alphanumeric() || "+/=".contains(c);
    if key.len() > KEY_LIMIT || code.len() < KEY_HEAD || !code.chars().all(base64) {
        return Err(("invalid_params", "key is not an ADB public key".to_owned()));
    }
    let name = checked(name, "the key's name", |c| c.is_ascii_alphanumeric() || "@._- ".contains(c))?;
    add_key(Path::new(ADB_KEYS), code, name).map_err(|error| ("internal_error", format!("{ADB_KEYS}: {error}")))?;
    Ok(json!({}))
}

fn add_key(path: &Path, code: &str, name: &str) -> io::Result<()> {
    let known = fs::read_to_string(path).unwrap_or_default();
    if known.lines().any(|line| line.starts_with(&code[..KEY_HEAD])) {
        return Ok(());
    }
    let mut file = fs::OpenOptions::new().create(true).append(true).mode(0o640).open(path)?;
    let start = if known.is_empty() || known.ends_with('\n') { "" } else { "\n" };
    file.write_all(format!("{start}{code} {name}\n").as_bytes())?;
    chown(path, Some(AID_SYSTEM), Some(AID_SHELL))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_with_anything_else_in_it_is_refused() {
        let code = "Q".repeat(700);
        for key in ["short".to_owned(), format!("{code}\n{code} a"), format!("{code} a\nb"), format!("{code};id a")] {
            assert_eq!(trust(&json!({"key": key})).unwrap_err().0, "invalid_params", "{key}");
        }
    }

    #[test]
    fn a_key_is_added_once_on_a_line_of_its_own() {
        let path = std::env::temp_dir().join(format!("agent-adb-keys-{}", std::process::id()));
        fs::write(&path, "other key").unwrap();
        let code = "QAAAAK".repeat(100);
        for _ in 0..2 {
            // Only root may give the file to another user; the key is written before that.
            let _ = add_key(&path, &code, "user@pc");
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("other key\n{code} user@pc\n"));
        fs::remove_file(path).unwrap();
    }
}
