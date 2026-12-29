// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The optional apps of the image (ADR 0051): the clock, the calculator and others that a device has only when its owner
//! picks them (`luz-config` `apps`, `ro.boot.luzarix.apps`: their names, `clock,music`).
//!
//! - `luzarix-agentd apps`, run once by init before Android reads its rules (`luzarix-apps.rc`): lays an empty file over the
//!   rule that keeps a picked app off the device. So a new device has them from its first screen on.
//! - After the boot, in the daemon: what the owner changed since. The names a device was given are kept in
//!   `/data/luzarix/apps`; only a change is applied, so an app the user removes on the device stays removed.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::fs;
use std::io;
use std::path::Path;
use std::ptr;
use std::thread;
use std::time::Duration;

use crate::log;
use crate::ops::{booted, run};

const PROPERTY: &str = "ro.boot.luzarix.apps";
/// Name to package, written by the image pipeline (`rom/pipeline/luzrom/app_set.py`).
const OFFERED: &str = "/product/etc/luzarix/apps.json";
const RULES: &str = "/product/etc/sysconfig";
const NO_RULE: &str = "/product/etc/luzarix/app-picked.xml";
const GIVEN: &str = "/data/luzarix/apps";
const BOOT_POLL: Duration = Duration::from_secs(1);

type Names = BTreeSet<String>;

/// The subcommand: exit status 0 when every picked app will be on a new device.
pub fn cli() -> i32 {
    let (offered, picked) = (offered(), picked());
    let failed = known(&picked, &offered).filter(|name| {
        let rule = format!("{RULES}/luzarix-app-{name}.xml");
        lay(NO_RULE, &rule).inspect_err(|error| eprintln!("luzarix-agentd: {rule}: {error}")).is_err()
    });
    i32::from(failed.count() > 0)
}

/// Starts the part after the boot; an image without optional apps has nothing to wait for.
pub fn start() {
    let offered = offered();
    if offered.is_empty() {
        return;
    }
    thread::spawn(move || {
        while !booted() {
            thread::sleep(BOOT_POLL);
        }
        let pm = |args: &[&str]| run("/system/bin/pm", args).map(|_| ()).map_err(|(_, error)| error);
        apply(&offered, &picked(), Path::new(GIVEN), &pm);
    });
}

fn offered() -> BTreeMap<String, String> {
    fs::read(OFFERED).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
}

fn picked() -> Names {
    names(&run("/system/bin/getprop", &[PROPERTY]).unwrap_or_default())
}

fn names(text: &str) -> Names {
    text.split([',', '\n']).map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect()
}

/// The picked names that the image has: only they become part of a path.
fn known<'a>(picked: &'a Names, offered: &'a BTreeMap<String, String>) -> impl Iterator<Item = &'a String> {
    picked.iter().filter(|name| offered.contains_key(*name))
}

fn lay(file: &str, over: &str) -> io::Result<()> {
    let (file, over) = (CString::new(file)?, CString::new(over)?);
    // SAFETY: both paths are NUL-terminated and outlive the call; a bind mount takes neither a type nor data.
    match unsafe { libc::mount(file.as_ptr(), over.as_ptr(), ptr::null(), libc::MS_BIND, ptr::null()) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Installs what is newly picked and removes what no longer is; a name whose step failed is tried again at the next start.
fn apply(offered: &BTreeMap<String, String>, picked: &Names, given: &Path, pm: &dyn Fn(&[&str]) -> Result<(), String>) {
    let before = names(&fs::read_to_string(given).unwrap_or_default());
    let mut now = before.clone();
    for (name, package) in offered {
        let done = match (before.contains(name), picked.contains(name)) {
            (false, true) => pm(&["install-existing", "--user", "0", package]).map(|()| now.insert(name.clone())),
            (true, false) => pm(&["uninstall", "--user", "0", package]).map(|()| now.remove(name)),
            _ => continue,
        };
        match done {
            Ok(_) => log(&format!("apps: {name}: {}", if now.contains(name) { "on the device" } else { "removed" })),
            Err(error) => log(&format!("apps: {name}: {error}")),
        }
    }
    if now == before {
        return;
    }
    let text: String = now.iter().map(|name| format!("{name}\n")).collect();
    let kept = given.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(given, text));
    if let Err(error) = kept {
        log(&format!("apps: {}: {error}", given.display()));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn image() -> BTreeMap<String, String> {
        [("clock", "org.clock"), ("music", "org.music")].map(|(name, package)| (name.into(), package.into())).into()
    }

    #[test]
    fn only_names_of_the_image_become_paths() {
        let (picked, image) = (names("music, ../../x,clock,\n"), image());
        assert_eq!(known(&picked, &image).collect::<Vec<_>>(), ["clock", "music"]);
        assert!(names("\n").is_empty(), "a device without the property");
    }

    #[test]
    fn only_a_change_is_applied() {
        let given = std::env::temp_dir().join(format!("agent-apps-{}", std::process::id())).join("apps");
        let _ = fs::remove_file(&given);
        let calls = RefCell::new(Vec::new());
        let start = |picked: &str, works: bool| {
            let pm = |args: &[&str]| {
                calls.borrow_mut().push(format!("{} {}", args[0], args[3]));
                if works { Ok(()) } else { Err("busy".to_owned()) }
            };
            apply(&image(), &names(picked), &given, &pm);
            calls.take()
        };
        assert!(start("", true).is_empty());
        assert_eq!(start("clock", false), ["install-existing org.clock"]);
        assert_eq!(start("clock", true), ["install-existing org.clock"], "tried again");
        assert!(start("clock", true).is_empty(), "what the user did since stays");
        assert_eq!(start("music", true), ["uninstall org.clock", "install-existing org.music"]);
        assert_eq!(start("", true), ["uninstall org.music"]);
        assert!(start("", true).is_empty());
        fs::remove_dir_all(given.parent().unwrap()).unwrap();
    }
}
