// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Android's network watchlist stays off. It reports which apps speak to the addresses of a list the phone's maker
//! brings; AOSP has none. Still it reads every installed app from end to end at the first boot and once a day, a gigabyte
//! that then lies in the device's memory. `network_watchlist_enabled` is Android's own switch.
//!
//! - `luzarix-agentd first-settings`, run once by init before Android starts (`luzarix-agent.rc`): the service looks at the
//!   switch a tenth of a second after there are settings, and nobody who waits for them is surely quicker. So a new
//!   device gets its file of global settings with this one in it; Android reads it and adds all its own.
//! - In the daemon: a device that was made with an older image.

use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, chown};
use std::path::Path;
use std::thread;

use crate::log;
use crate::ops::run;

/// Made by init, as Android makes it (`luzarix-agent.rc`).
const USER: &str = "/data/system/users/0";
const GLOBAL: &str = "settings_global.xml";
/// A device that has one of these has started before; its settings are Android's alone.
const STARTED: [&str; 3] = ["settings_global.xml", "settings_secure.xml", "../../packages.xml"];
const AID_SYSTEM: u32 = 1000;
const SWITCH: &str = "network_watchlist_enabled";

/// The subcommand: exit status 0 when a new device has the file, or the device is not new.
pub fn cli() -> i32 {
    let build = run("/system/bin/getprop", &["ro.build.id"]).unwrap_or_default();
    match lay(Path::new(USER), &build, &|path| chown(path, Some(AID_SYSTEM), Some(AID_SYSTEM))) {
        Ok(_) => 0,
        Err(error) => {
            eprintln!("luzarix-agentd: {USER}/{GLOBAL}: {error}");
            1
        }
    }
}

/// Whether the device is new and has got the file.
fn lay(user: &Path, build: &str, own: &dyn Fn(&Path) -> io::Result<()>) -> io::Result<bool> {
    if STARTED.iter().any(|name| user.join(name).exists()) {
        return Ok(false);
    }
    // Under another name first: Android does not start with half a file.
    let part = user.join(format!("{GLOBAL}.part"));
    fs::write(&part, first_settings(build))?;
    fs::set_permissions(&part, fs::Permissions::from_mode(0o600))?;
    own(&part)?;
    fs::File::open(&part)?.sync_all()?;
    fs::rename(&part, user.join(GLOBAL))?;
    Ok(true)
}

/// The text form of Android's settings files. The build that made them is noted by Android only when it finds no file.
fn first_settings(build: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    let noted = if !build.is_empty() && build.chars().all(plain) {
        format!("  <setting id=\"2\" name=\"database_creation_buildid\" value=\"{build}\" package=\"android\" />\n")
    } else {
        String::new()
    };
    format!(
        "<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n<settings version=\"-1\">\n  \
         <setting id=\"1\" name=\"{SWITCH}\" value=\"0\" package=\"android\" />\n{noted}</settings>\n"
    )
}

pub fn start() {
    // `-w` waits for the settings; they are there within a second or two.
    thread::spawn(|| {
        if let Err((_, error)) = run("/system/bin/cmd", &["-w", "settings", "put", "global", SWITCH, "0"]) {
            log(&format!("network watchlist: {error}"));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("luz-first-settings-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join("users/0")).unwrap();
        root
    }

    #[test]
    fn a_device_never_started_gets_the_switch_and_nothing_else() {
        let root = folder("never");
        let user = root.join("users/0");
        assert!(lay(&user, "CP2A.260605.016", &|_| Ok(())).unwrap());
        let text = fs::read_to_string(user.join(GLOBAL)).unwrap();
        assert!(text.contains(r#"name="network_watchlist_enabled" value="0" package="android""#), "{text}");
        assert!(text.contains(r#"name="database_creation_buildid" value="CP2A.260605.016""#), "{text}");
        assert_eq!(text.matches("<setting ").count(), 2);
        assert_eq!(fs::metadata(user.join(GLOBAL)).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read_dir(&user).unwrap().count(), 1, "no part of a file is left");
        assert!(!lay(&user, "X", &|_| Ok(())).unwrap(), "the next start leaves it alone");
        assert_eq!(fs::read_to_string(user.join(GLOBAL)).unwrap(), text);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_device_that_has_started_keeps_its_own() {
        for name in ["users/0/settings_secure.xml", "packages.xml"] {
            let root = folder("started");
            fs::write(root.join(name), "").unwrap();
            assert!(!lay(&root.join("users/0"), "X", &|_| Ok(())).unwrap(), "{name}");
            assert!(!root.join("users/0").join(GLOBAL).exists());
            fs::remove_dir_all(root).ok();
        }
    }

    #[test]
    fn a_strange_build_id_does_not_become_part_of_the_file() {
        for build in ["", "a\"/><setting"] {
            assert_eq!(first_settings(build).matches("<setting ").count(), 1, "{build}");
        }
    }
}
