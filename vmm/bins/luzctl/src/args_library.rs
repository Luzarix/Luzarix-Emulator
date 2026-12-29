// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `images …`, `layers …` and `profiles …` of the command line.

use crate::args::{Command, Words};

pub fn images(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or("usage: luzctl images list|pull|import|prepare|recipe|rm")?;
    if verb == "recipe" {
        return crate::args_recipe::recipe(rest);
    }
    let mut words = Words::split(rest)?;
    match verb.as_str() {
        "list" => words.finish(0, "images list").map(|_| Command::ImagesList),
        "pull" => crate::args_pull::image(words),
        "prepare" => crate::args_prepare::image(words),
        "import" => {
            let usage = "images import <path> [--base IMAGE] [--id ID] [--no-boot-check]";
            let base = words.value("--base");
            let id = words.value("--id");
            let check_boot = !words.flag("--no-boot-check");
            let path = words.finish(1, usage)?.remove(0);
            Ok(Command::ImagesImport {
                path,
                base,
                id,
                check_boot,
            })
        }
        "rm" => {
            let image = words.finish(1, "images rm <image>")?.remove(0);
            Ok(Command::ImagesRm { image })
        }
        other => Err(format!("unknown images command `{other}`")),
    }
}

pub fn layers(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or("usage: luzctl layers list|add|rm|refresh")?;
    let mut words = Words::split(rest)?;
    match verb.as_str() {
        "list" => words.finish(0, "layers list").map(|_| Command::LayersList),
        "add" => {
            let name = words.value("--name");
            let path = words
                .finish(1, "layers add <package> [--name NAME]")?
                .remove(0);
            Ok(Command::LayersAdd { path, name })
        }
        "rm" => {
            let layer = words.finish(1, "layers rm <layer>")?.remove(0);
            Ok(Command::LayersRm { layer })
        }
        "refresh" => {
            let usage = "layers refresh <layer> --from <device> [--name NAME]";
            let device = words
                .value("--from")
                .ok_or(format!("usage: luzctl {usage}"))?;
            let name = words.value("--name");
            let layer = words.finish(1, usage)?.remove(0);
            Ok(Command::LayersRefresh {
                layer,
                device,
                name,
            })
        }
        other => Err(format!("unknown layers command `{other}`")),
    }
}

pub fn profiles(rest: &[String]) -> Result<Command, String> {
    let usage = "profiles list";
    let words = Words::split(rest)?.finish(1, usage)?;
    match words[0].as_str() {
        "list" => Ok(Command::ProfilesList),
        other => Err(format!("unknown profiles command `{other}`")),
    }
}
