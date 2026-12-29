// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Builds a layer from a package without the service, to check a package or the builder by hand:
//!
//!     cargo run -p luz-layers --example build_layer -- PACKAGE FOLDER

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [source, dir] = args.as_slice() else {
        println!("usage: build_layer PACKAGE FOLDER");
        return ExitCode::from(2);
    };
    let mut last = String::new();
    let result = luz_layers::build(source, dir, &mut |stage, percent| {
        let now = format!("{stage} {}", percent / 10 * 10);
        if now != last {
            println!("{now} %");
            last = now;
        }
    });
    match result {
        Ok(built) => {
            println!("{built:#?}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
