// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `devices …` and `device <name> …` of the command line.

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::args::{Command, DeviceAction, Words, base_config, labels};
use crate::args_config;

const CREATE: &str = "devices create <name> --image ID [--cpus N] [--memory MiB] [--size WxH] [--dpi N] \
[--network wifi|none|mobile:CC[:MCCMNC[:2g|3g|4g|5g]]] [--proxy URL|PROXY] [--wallpaper NAME] [--keep-on] [--layer ID]... \
[--graphics auto|gpu|host-cpu|guest-cpu] [--power performance|balanced|eco] [--recovery off|failure|frozen] [--app NAME]... [--time-zone ZONE] [--no-root] [--label k=v]... \
[--config FILE] [--plain-image]";
const EDIT: &str = "devices edit <device> [--name NAME] [--label k=v]... [--config FILE] [--proxy URL|PROXY|none] [--force]";

pub fn devices(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or("usage: luzctl devices list|create|edit|rm|clone|start|stop|kill")?;
    let mut words = Words::split(rest)?;
    let command = match verb.as_str() {
        "list" => {
            words.finish(0, "devices list")?;
            Command::DevicesList
        }
        "create" => create(words)?,
        "edit" => edit(words)?,
        "rm" => {
            let force = words.flag("--force");
            let device = words.finish(1, "devices rm <device> [--force]")?.remove(0);
            Command::DevicesRm { device, force }
        }
        "clone" => {
            let mut names = words.finish(2, "devices clone <device> <name>")?;
            let name = names.remove(1);
            Command::DevicesClone {
                device: names.remove(0),
                name,
            }
        }
        "start" => {
            let (wait, cold) = (words.flag("--wait"), words.flag("--cold"));
            let device = words
                .finish(1, "devices start <device> [--wait] [--cold]")?
                .remove(0);
            Command::DevicesStart { device, wait, cold }
        }
        "stop" => stop(words)?,
        "suspend" => crate::args_snapshots::suspend(words)?,
        "kill" => {
            let force = words.flag("--force");
            let device = words
                .finish(1, "devices kill <device> [--force]")?
                .remove(0);
            Command::DevicesKill { device, force }
        }
        other => return Err(format!("unknown devices command `{other}`")),
    };
    Ok(command)
}

fn edit(mut words: Words) -> Result<Command, String> {
    let mut changes = json!({});
    if let Some(name) = words.value("--name") {
        changes["name"] = json!(name);
    }
    let pairs = words.values("--label");
    if !pairs.is_empty() {
        changes["labels"] = json!(labels(pairs)?);
    }
    if let Some(file) = words.value("--config") {
        changes["config"] = read_json(&file)?;
    }
    if words.flag("--force") {
        changes["force"] = json!(true);
    }
    let proxy = words.value("--proxy");
    let device = words.finish(1, EDIT)?.remove(0);
    Ok(Command::DevicesEdit {
        device,
        changes,
        proxy,
    })
}

fn stop(mut words: Words) -> Result<Command, String> {
    let force = words.flag("--force");
    let timeout_ms = words.number("--timeout-ms")?;
    let usage = "devices stop <device> [--force] [--timeout-ms N]";
    let device = words.finish(1, usage)?.remove(0);
    Ok(Command::DevicesStop {
        device,
        force,
        timeout_ms,
    })
}

fn create(mut words: Words) -> Result<Command, String> {
    let mut config = match words.value("--config") {
        Some(file) => read_json(&file)?,
        None => base_config(),
    };
    if let Some(image) = words.value("--image") {
        config["image"] = json!({ "id": image });
    }
    if config.get("image").is_none() {
        return Err(format!("--image is needed (usage: luzctl {CREATE})"));
    }
    args_config::members(&mut words, &mut config)?;
    let labels = labels(words.values("--label"))?;
    let plain = words.flag("--plain-image");
    let proxy = words.value("--proxy");
    let name = words.finish(1, CREATE)?.remove(0);
    Ok(Command::DevicesCreate {
        name,
        labels,
        config,
        proxy,
        plain,
    })
}

pub fn device(rest: &[String]) -> Result<Command, String> {
    let usage =
        "device <device> info|health|tap|swipe|text|key|screenshot|install|put|diagnose|call ...";
    let (device, rest) = rest.split_first().ok_or(format!("usage: luzctl {usage}"))?;
    let (verb, rest) = rest.split_first().ok_or(format!("usage: luzctl {usage}"))?;
    if verb == "diagnose" {
        return Ok(Command::Device {
            device: device.clone(),
            action: DeviceAction::Diagnose(crate::args_diagnose::diagnose(rest)?),
        });
    }
    let words = Words::split(rest)?;
    let action = match verb.as_str() {
        "info" => {
            words.finish(0, "device <device> info")?;
            DeviceAction::Info
        }
        "health" => {
            words.finish(0, "device <device> health")?;
            DeviceAction::Health
        }
        "tap" => {
            let at = numbers(words.finish(2, "device <device> tap <x> <y>")?)?;
            DeviceAction::Tap { x: at[0], y: at[1] }
        }
        "swipe" => {
            let at = numbers(words.finish(4, "device <device> swipe <x1> <y1> <x2> <y2>")?)?;
            DeviceAction::Swipe {
                from: (at[0], at[1]),
                to: (at[2], at[3]),
            }
        }
        "text" => DeviceAction::Text(words.finish(1, "device <device> text <text>")?.remove(0)),
        "key" => DeviceAction::Key(words.finish(1, "device <device> key <KEY_NAME>")?.remove(0)),
        "screenshot" => {
            let file = words
                .finish(1, "device <device> screenshot <file.png>")?
                .remove(0);
            DeviceAction::Screenshot(PathBuf::from(file))
        }
        "install" => {
            let usage = "device <device> install <apk>...";
            DeviceAction::Install(words.positional_up_to(usize::MAX, usage)?)
        }
        "put" => {
            let usage = "device <device> put <file>...";
            DeviceAction::Put(words.positional_up_to(usize::MAX, usage)?)
        }
        "call" => call(words)?,
        other => return Err(format!("unknown device command `{other}`")),
    };
    Ok(Command::Device {
        device: device.clone(),
        action,
    })
}

fn call(words: Words) -> Result<DeviceAction, String> {
    let usage = "device <device> call <lvmp method> [<json params>]";
    let mut positional = words.positional_up_to(2, usage)?;
    let params = match positional.len() {
        2 => Some(serde_json::from_str(&positional.remove(1)).map_err(|e| format!("params: {e}"))?),
        _ => None,
    };
    Ok(DeviceAction::Call {
        method: positional.remove(0),
        params,
    })
}

fn numbers(words: Vec<String>) -> Result<Vec<u32>, String> {
    words
        .iter()
        .map(|w| {
            w.parse()
                .map_err(|_| format!("`{w}` is not a pixel position"))
        })
        .collect()
}

fn read_json(file: &str) -> Result<Value, String> {
    let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))
}

#[cfg(test)]
mod tests {
    use crate::args::parse;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn command_lines() {
        let lines = [
            "--json devices create Phone --image android-17-x86_64-luz --cpus 4 --memory 4096 --size 1080x2400 --dpi 420 --network mobile:DE:26201:5g --keep-on --label team=qa",
            "devices create Phone --image img --graphics gpu --plain-image",
            "devices create Phone --image img --power eco --recovery frozen --app clock --app notes --time-zone Europe/Berlin --no-root",
            "devices edit Phone --name Tablet --force",
            "devices edit Phone --proxy none",
            "devices start Phone --wait",
            "devices stop Phone --timeout-ms 5000",
            "device Phone swipe 600 700 100 700",
            "device Phone call battery.set {\"level\":50}",
            "service stop --stop-devices",
            "images import C:/images/my-build --id my-build",
            "images import system.img.gz --base android-17-x86_64-luz --no-boot-check",
        ];
        let parsed: Vec<String> = lines
            .iter()
            .map(|line| format!("{line}\n=> {:?}", parse(&words(line))))
            .collect();
        insta::assert_snapshot!(parsed.join("\n\n"));
    }

    #[test]
    fn refusals() {
        let lines = [
            "devices create Phone",
            "devices create Phone --image x --network lte",
            "devices create Phone --image x --power turbo",
            "devices rm",
            "device Phone tap 10",
            "devices list --wait",
            "devices start Phone --timeout-ms",
            "teleport",
        ];
        let parsed: Vec<String> = lines
            .iter()
            .map(|line| format!("{line}\n=> {:?}", parse(&words(line))))
            .collect();
        insta::assert_snapshot!(parsed.join("\n\n"));
    }
}
