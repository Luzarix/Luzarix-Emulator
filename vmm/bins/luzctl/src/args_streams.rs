// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `streams …` of the command line (lea/1 1.6, `docs/stream.md`).

use crate::args::{Command, Words};

const START: &str = "streams start <device> <url> [--token TOKEN | --token-env NAME] [--fps N] [--bitrate-kbps N] [--codec h264|auto|hevc|av1] [--sound]";
const CODECS: [&str; 4] = ["h264", "auto", "hevc", "av1"];

pub fn streams(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or("usage: luzctl streams list|start|stop")?;
    let words = Words::split(rest)?;
    match verb.as_str() {
        "list" => {
            words.finish(0, "streams list")?;
            Ok(Command::StreamsList)
        }
        "start" => start(words),
        "stop" => {
            let stream = words.finish(1, "streams stop <stream>")?.remove(0);
            Ok(Command::StreamsStop { stream })
        }
        other => Err(format!("unknown streams command `{other}`")),
    }
}

fn start(mut words: Words) -> Result<Command, String> {
    let token = token(&mut words)?;
    let fps = words.number("--fps")?;
    let bitrate_kbps = words.number("--bitrate-kbps")?;
    let codec = words.value("--codec");
    if let Some(other) = codec.as_deref().filter(|codec| !CODECS.contains(codec)) {
        let known = CODECS.join(", ");
        return Err(format!("--codec is one of {known}, not `{other}`"));
    }
    let sound = words.flag("--sound");
    let mut positional = words.finish(2, START)?;
    let url = positional.remove(1);
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!(
            "the WHIP url starts with http:// or https://, not `{url}`"
        ));
    }
    Ok(Command::StreamsStart {
        device: positional.remove(0),
        url,
        token,
        fps,
        bitrate_kbps,
        codec,
        sound,
    })
}

/// The bearer token: given directly, or read from an environment variable so it stays out of process lists.
fn token(words: &mut Words) -> Result<Option<String>, String> {
    let direct = words.value("--token");
    let from_env = words.value("--token-env");
    match (direct, from_env) {
        (Some(_), Some(_)) => Err("give --token or --token-env, not both".into()),
        (Some(token), None) => Ok(Some(token)),
        (None, Some(name)) => std::env::var(&name)
            .map(Some)
            .map_err(|_| format!("the environment variable {name} is not set")),
        (None, None) => Ok(None),
    }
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
            "streams list",
            "--json streams list",
            "streams start Phone http://127.0.0.1:8889/phone/whip",
            "streams start Phone http://127.0.0.1:8889/phone/whip --sound",
            "streams start Phone http://127.0.0.1:8889/phone/whip --codec hevc",
            "streams start Phone https://media.example/whip --token t0k3n --fps 15 --bitrate-kbps 2500",
            "streams stop 3f2a9c1d",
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
            "streams",
            "streams start Phone",
            "streams start Phone http://x/whip --fps",
            "streams start Phone http://x/whip --fps fast",
            "streams start Phone http://x/whip --token a --token-env LUZCTL_NO_SUCH_VARIABLE",
            "streams start Phone http://x/whip --token-env LUZCTL_NO_SUCH_VARIABLE",
            "streams start Phone ftp://x/whip",
            "streams start Phone http://x/whip --wait",
            "streams start Phone http://x/whip --codec vp9",
            "streams stop",
            "streams list now",
            "streams pause 1",
        ];
        let parsed: Vec<String> = lines
            .iter()
            .map(|line| format!("{line}\n=> {:?}", parse(&words(line))))
            .collect();
        insta::assert_snapshot!(parsed.join("\n\n"));
    }
}
