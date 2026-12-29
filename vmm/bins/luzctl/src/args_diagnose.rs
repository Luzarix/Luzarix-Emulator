// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device <device> diagnose` of the command line (ADR 0045).

use std::path::PathBuf;

use crate::args::Words;

const USAGE: &str = "device <device> diagnose [--out FOLDER] [--trace SECONDS] [--memory]";

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnose {
    /// Where a copy of the bundle goes; the service keeps its own.
    pub out: Option<PathBuf>,
    pub trace_seconds: Option<u64>,
    /// The newest minidump goes in.
    pub memory: bool,
}

pub(crate) fn diagnose(rest: &[String]) -> Result<Diagnose, String> {
    // Elsewhere `--memory` has a value.
    let memory = rest.iter().any(|word| word == "--memory");
    let rest: Vec<String> = rest
        .iter()
        .filter(|word| *word != "--memory")
        .cloned()
        .collect();
    let mut words = Words::split(&rest)?;
    let parsed = Diagnose {
        out: words.value("--out").map(PathBuf::from),
        trace_seconds: words.number("--trace")?,
        memory,
    };
    if parsed
        .trace_seconds
        .is_some_and(|seconds| !(1..=60).contains(&seconds))
    {
        return Err("--trace takes 1 to 60 seconds".into());
    }
    words.finish(0, USAGE)?;
    Ok(parsed)
}
