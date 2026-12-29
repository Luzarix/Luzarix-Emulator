// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The command reference (`luzctl/README.md`), also what `luzctl <group> --help` prints.

const README: &str = include_str!("../../../../luzctl/README.md");

/// The commands of one group as the reference writes them; `None` when there is no such group.
pub(crate) fn of_group(group: &str) -> Option<String> {
    // Both spellings are understood: `image` and `images`, `snapshot` and `snapshots`.
    let names: &[&str] = match group {
        "image" | "images" => &["image", "images"],
        "snapshot" | "snapshots" => &["snapshot"],
        other => &[other],
    };
    let found: Vec<String> = commands()
        .into_iter()
        .filter(|command| names.contains(&group_of(command)))
        .collect();
    (!found.is_empty()).then(|| found.join("\n"))
}

/// The block under "Commands": each command with the lines that go on with it.
fn commands() -> Vec<String> {
    let block = README
        .split_once("## Commands")
        .and_then(|(_, rest)| rest.split("```").nth(1))
        .unwrap_or_default();
    let mut commands: Vec<String> = Vec::new();
    for line in block.lines().filter(|line| !line.trim().is_empty()) {
        match commands.last_mut() {
            Some(last) if line.starts_with(' ') => {
                last.push('\n');
                last.push_str(line);
            }
            _ => commands.push(line.to_string()),
        }
    }
    commands
}

fn group_of(command: &str) -> &str {
    let mut words = command
        .split_whitespace()
        .skip(1)
        .filter(|word| *word != "[--json]");
    words.next().unwrap_or_default()
}

#[cfg(test)]
#[path = "reference_tests.rs"]
mod tests;
