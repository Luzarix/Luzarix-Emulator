// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Every command of the reference is one that `luzctl` understands, with each of its options.

use super::*;
use crate::args::{Command, parse};

/// The most alternatives (`a|b|c`) that a word or a bracket of the reference has.
const ALTERNATIVES: usize = 4;

/// Something a user could write in the place of a word of the reference.
fn example(word: &str) -> String {
    let word = word
        .trim_end_matches("...")
        .trim_matches(|c| c == '<' || c == '>');
    match word {
        "x" | "y" | "x1" | "y1" | "x2" | "y2" | "N" | "MiB" | "seconds" => "4",
        "WxH" => "720x1280",
        "json_params" => "{}",
        "address:port" => "127.0.0.1:9",
        "URL" | "url" => "socks5://127.0.0.1:9",
        "whip_url" => "http://127.0.0.1:9/phone/whip",
        // A variable that is set, for `--token-env NAME`.
        "NAME" => "PATH",
        // Read at once; any JSON object will do.
        "FILE" => concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/api.schema.json"),
        other => other,
    }
    .to_string()
}

/// One way to write a command: without what is in brackets, or with all of it; of alternatives the one at `pick`.
fn written(command: &str, whole: bool, pick: usize) -> Vec<String> {
    let chosen = |text: &str, between: &str| {
        let ways: Vec<&str> = text.split(between).collect();
        ways[pick.min(ways.len() - 1)].to_string()
    };
    let mut text = command
        .replace("[--json] ", "")
        .replace("mobile:CC[:MCCMNC[:2g|3g|4g|5g]]", "mobile:DE")
        .replace("[@version]", "");
    while let Some(end) = text.find(']') {
        let start = text[..end].rfind('[').expect("a bracket that opens");
        let inside = if whole {
            chosen(&text[start + 1..end], " | ")
        } else {
            String::new()
        };
        text.replace_range(start..=end, &inside);
    }
    let mut named = false;
    let joined: String = text
        .chars()
        .map(|c| {
            named = c == '<' || (named && c != '>');
            if named && c == ' ' { '_' } else { c }
        })
        .collect();
    joined
        .split_whitespace()
        .skip(1)
        .filter(|word| *word != "...")
        .map(|word| example(&chosen(word, "|")))
        .collect()
}

#[test]
fn every_command_of_the_reference_is_understood() {
    let commands = commands();
    assert!(commands.len() > 50, "only {} commands", commands.len());
    let mut refused = Vec::new();
    for command in commands.iter().filter(|c| !c.starts_with("luzctl <group>")) {
        for (whole, pick) in [false, true]
            .into_iter()
            .flat_map(|whole| (0..ALTERNATIVES).map(move |pick| (whole, pick)))
        {
            let words = written(command, whole, pick);
            match parse(&words) {
                // `proxies update` without an option is understood.
                Err(why) if !why.starts_with("nothing to change") => {
                    refused.push(format!("{}: {why}", words.join(" ")));
                }
                _ => {}
            }
        }
    }
    refused.dedup();
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}

#[test]
fn a_group_says_its_own_commands() {
    let help = |words: &[&str]| {
        let words: Vec<String> = words.iter().map(ToString::to_string).collect();
        match parse(&words).map(|invocation| invocation.command) {
            Ok(Command::HelpOf(text)) => text,
            other => panic!("{words:?}: {other:?}"),
        }
    };
    let devices = help(&["devices", "--help"]);
    assert!(devices.contains("devices start <device> [--wait] [--cold]"));
    assert!(devices.contains("[--power performance|balanced|eco]"));
    assert!(!devices.contains("streams"));
    assert_eq!(help(&["devices", "create", "--help"]), devices);
    assert_eq!(help(&["image", "-h"]), help(&["images", "--help"]));
    assert!(help(&["snapshots", "--help"]).contains("snapshot save"));
    assert!(parse(&["nothing".into(), "--help".into()]).is_err());
}
