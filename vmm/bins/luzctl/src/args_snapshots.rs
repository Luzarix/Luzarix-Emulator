// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `snapshot …` and `devices suspend` of the command line (ADR 0040).

use crate::args::{Command, Words};

const USAGE: &str = "snapshot list <device> | snapshot save|load|delete <device> <name> [--force]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotCommand {
    List { device: String },
    Change { verb: Verb, target: Target },
    Suspend { device: String, force: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Save,
    Load,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub device: String,
    pub name: String,
    pub force: bool,
}

pub fn snapshots(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or_else(|| format!("usage: luzctl {USAGE}"))?;
    let mut words = Words::split(rest)?;
    let verb = match verb.as_str() {
        "list" => {
            let device = words.finish(1, "snapshot list <device>")?.remove(0);
            return Ok(Command::Snapshots(SnapshotCommand::List { device }));
        }
        "save" => Verb::Save,
        "load" => Verb::Load,
        "delete" => Verb::Delete,
        other => return Err(format!("unknown snapshot command `{other}`")),
    };
    let force = words.flag("--force");
    let mut names = words.finish(2, USAGE)?;
    let name = names.remove(1);
    let target = Target {
        device: names.remove(0),
        name,
        force,
    };
    Ok(Command::Snapshots(SnapshotCommand::Change { verb, target }))
}

/// `devices suspend`, after its verb.
pub fn suspend(mut words: Words) -> Result<Command, String> {
    let force = words.flag("--force");
    let device = words
        .finish(1, "devices suspend <device> [--force]")?
        .remove(0);
    Ok(Command::Snapshots(SnapshotCommand::Suspend {
        device,
        force,
    }))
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
    fn a_snapshot_has_a_device_and_a_name() {
        let target = Target {
            device: "Phone".into(),
            name: "clean".into(),
            force: true,
        };
        let expected = SnapshotCommand::Change {
            verb: Verb::Load,
            target,
        };
        assert_eq!(
            command("snapshot load Phone clean --force"),
            Ok(Command::Snapshots(expected))
        );
        let suspend = SnapshotCommand::Suspend {
            device: "Phone".into(),
            force: false,
        };
        assert_eq!(
            command("devices suspend Phone"),
            Ok(Command::Snapshots(suspend))
        );
        for refused in ["snapshot", "snapshot save Phone", "snapshot rename a b"] {
            assert!(command(refused).is_err(), "{refused}");
        }
    }
}
