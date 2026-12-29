// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luzd encoder-probe`, the child of the service that tries one video encoder (ADR 0048).

use std::process::{Command, Output};

fn probe(args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_luzd"));
    command.arg("encoder-probe").args(args);
    command.output().expect("luzd starts")
}

#[test]
fn a_probe_answers_and_ends_without_serving() {
    for codec in ["h264", "hevc", "av1"] {
        let said = String::from_utf8(probe(&["pixels", codec]).stdout).expect("text");
        println!("{codec}: {said:?}");
        let lines: Vec<&str> = said.lines().collect();
        assert!(
            matches!(lines[..], ["runs", _, _] | ["refused", _]),
            "{said:?}"
        );
    }
    for wrong in [&[][..], &["pixels"], &["pixels", "vp9"], &["card", "h264"]] {
        let ended = probe(wrong);
        assert_eq!(ended.status.code(), Some(2), "{wrong:?}");
        assert!(ended.stdout.is_empty());
    }
}
