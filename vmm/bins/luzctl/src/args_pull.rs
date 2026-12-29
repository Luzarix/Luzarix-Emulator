// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `catalog`, `images pull`, `runtime …`, `pull …` and `network …` of the command line.

use crate::args::{Command, Words};

/// Downloads from the releases (ADR 0028).
#[derive(Debug, Clone, PartialEq)]
pub enum PullCommand {
    Catalog {
        refresh: bool,
    },
    Image {
        image: String,
        version: Option<String>,
    },
    RuntimeList,
    Runtime {
        version: Option<String>,
    },
    Cancel {
        item: String,
    },
}

pub fn catalog(rest: &[String]) -> Result<Command, String> {
    let mut words = Words::split(rest)?;
    let refresh = words.flag("--refresh");
    words.finish(0, "catalog [--refresh]")?;
    Ok(Command::Pull(PullCommand::Catalog { refresh }))
}

/// `images pull`, after its verb.
pub fn image(mut words: Words) -> Result<Command, String> {
    let version = words.value("--version");
    let image = words
        .finish(1, "images pull <image> [--version V]")?
        .remove(0);
    Ok(Command::Pull(PullCommand::Image { image, version }))
}

pub fn runtime(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or("usage: luzctl runtime list|pull")?;
    let mut words = Words::split(rest)?;
    let command = match verb.as_str() {
        "list" => {
            words.finish(0, "runtime list")?;
            PullCommand::RuntimeList
        }
        "pull" => {
            let version = words.value("--version");
            words.finish(0, "runtime pull [--version V]")?;
            PullCommand::Runtime { version }
        }
        other => return Err(format!("unknown runtime command `{other}`")),
    };
    Ok(Command::Pull(command))
}

pub fn pull(rest: &[String]) -> Result<Command, String> {
    let usage = "pull cancel <id>@<version>";
    match rest.split_first() {
        Some((verb, rest)) if verb == "cancel" => {
            let item = Words::split(rest)?.finish(1, usage)?.remove(0);
            Ok(Command::Pull(PullCommand::Cancel { item }))
        }
        _ => Err(format!("usage: luzctl {usage}")),
    }
}

pub fn network(rest: &[String]) -> Result<Command, String> {
    let usage = "network operators [--country CC]";
    match rest.split_first() {
        Some((verb, rest)) if verb == "operators" => {
            let mut words = Words::split(rest)?;
            let country = words.value("--country");
            words.finish(0, usage)?;
            Ok(Command::NetworkOperators { country })
        }
        _ => Err(format!("usage: luzctl {usage}")),
    }
}

#[cfg(test)]
mod tests {
    use crate::args::parse;

    #[test]
    fn downloads_and_operators() {
        let parsed: Vec<String> = [
            "catalog",
            "catalog --refresh",
            "images pull android-17-x86_64-luz",
            "images pull android-17-x86_64-luz --version 2026.12.6",
            "images pull",
            "runtime list",
            "runtime pull",
            "runtime pull --version 0.1.0",
            "runtime start",
            "pull cancel android-17-x86_64-luz@2026.12.6",
            "pull",
            "network operators --country DE",
            "network",
        ]
        .iter()
        .map(|line| {
            let args: Vec<String> = line.split(' ').map(String::from).collect();
            let result = parse(&args).map(|invocation| invocation.command);
            format!("{line}\n    {result:?}")
        })
        .collect();
        insta::assert_snapshot!(parsed.join("\n\n"));
    }
}
