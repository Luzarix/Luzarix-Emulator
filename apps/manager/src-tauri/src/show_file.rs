// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Shows a file in its folder, selected, in the system's own file manager. Nothing is opened or run.

use std::io;
use std::path::Path;
use std::process::Command;

pub fn show_file(file: &Path) -> io::Result<()> {
    command(file).spawn().map(drop)
}

/// Explorer reads its command line itself: the quotes stand around the path, not around the whole argument.
#[cfg(windows)]
fn command(file: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut explorer = Command::new("explorer");
    explorer.raw_arg(selecting(&file.to_string_lossy()));
    explorer
}

#[cfg(not(windows))]
fn command(file: &Path) -> Command {
    let mut open = Command::new("open");
    open.arg("-R").arg(file);
    open
}

/// The path of a file that exists: it holds no quotes.
#[cfg(windows)]
fn selecting(file: &str) -> String {
    format!("/select,\"{}\"", file.replace('/', "\\"))
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn the_quotes_stand_around_the_path() {
        let argument = super::selecting("my files, new/phone.zip");
        assert_eq!(argument, "/select,\"my files, new\\phone.zip\"");
    }
}
