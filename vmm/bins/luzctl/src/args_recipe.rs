// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `image recipe …` of the command line (ADR 0033).

use crate::args::{Command, Words};

const USAGE: &str = "image recipe init|check|build <folder> [--image ID] [--name NAME]";

/// `image recipe …`; `folder` holds `recipe.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipeCommand {
    /// Writes the example recipe; needs no service.
    Init { folder: String },
    Check {
        folder: String,
        image: Option<String>,
    },
    Build {
        folder: String,
        image: Option<String>,
        name: Option<String>,
    },
}

/// After `images recipe`.
pub fn recipe(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or_else(|| format!("usage: luzctl {USAGE}"))?;
    let mut words = Words::split(rest)?;
    let command = match verb.as_str() {
        "init" => RecipeCommand::Init {
            folder: words.finish(1, "image recipe init <folder>")?.remove(0),
        },
        "check" => {
            let image = words.value("--image");
            let usage = "image recipe check <folder> [--image ID]";
            RecipeCommand::Check {
                folder: words.finish(1, usage)?.remove(0),
                image,
            }
        }
        "build" => {
            let (image, name) = (words.value("--image"), words.value("--name"));
            let usage = "image recipe build <folder> [--image ID] [--name NAME]";
            RecipeCommand::Build {
                folder: words.finish(1, usage)?.remove(0),
                image,
                name,
            }
        }
        other => return Err(format!("unknown recipe command `{other}`")),
    };
    Ok(Command::Recipe(command))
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
    fn command_lines() {
        let folder = String::from("a");
        let init = RecipeCommand::Init {
            folder: folder.clone(),
        };
        let check = RecipeCommand::Check {
            folder: folder.clone(),
            image: Some("i".into()),
        };
        let build = RecipeCommand::Build {
            folder,
            image: None,
            name: Some("n".into()),
        };
        for (line, expected) in [
            ("image recipe init a", &init),
            ("images recipe init a", &init),
            ("image recipe check a --image i", &check),
            ("image recipe build --name n a", &build),
        ] {
            assert_eq!(command(line), Ok(Command::Recipe(expected.clone())));
        }
        for refused in [
            "image recipe",
            "image recipe init",
            "image recipe init a --image i",
            "image recipe check a --name n",
            "image recipe build a b",
            "image recipe make a",
        ] {
            assert!(command(refused).is_err(), "{refused}");
        }
    }
}
