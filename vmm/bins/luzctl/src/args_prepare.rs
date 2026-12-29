// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `images prepare` of the command line (ADR 0029).

use crate::args::{Command, Words};

const USAGE: &str = "images prepare <image> [--again | --cancel | --delete]";

/// What to do with an image's prepared disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepareAction {
    Make,
    /// Make it anew when there is one.
    Again,
    Cancel,
    Delete,
}

/// `images prepare`, after its verb.
pub fn image(mut words: Words) -> Result<Command, String> {
    let mut action = PrepareAction::Make;
    for (option, chosen) in [
        ("--again", PrepareAction::Again),
        ("--cancel", PrepareAction::Cancel),
        ("--delete", PrepareAction::Delete),
    ] {
        if words.flag(option) {
            if action != PrepareAction::Make {
                return Err(format!("usage: luzctl {USAGE}"));
            }
            action = chosen;
        }
    }
    let image = words.finish(1, USAGE)?.remove(0);
    Ok(Command::ImagesPrepare { image, action })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::parse;

    fn command(line: &str) -> Result<Command, String> {
        let args: Vec<String> = line.split(' ').map(String::from).collect();
        parse(&args).map(|invocation| invocation.command)
    }

    #[test]
    fn one_action_at_a_time() {
        for (options, action) in [
            ("", PrepareAction::Make),
            (" --again", PrepareAction::Again),
            (" --cancel", PrepareAction::Cancel),
            (" --delete", PrepareAction::Delete),
        ] {
            let expected = Command::ImagesPrepare {
                image: "a".into(),
                action,
            };
            assert_eq!(command(&format!("images prepare a{options}")), Ok(expected));
        }
        for refused in ["images prepare", "images prepare a --again --delete"] {
            assert!(
                command(refused)
                    .is_err_and(|text| text.starts_with("usage: luzctl images prepare"))
            );
        }
    }
}
