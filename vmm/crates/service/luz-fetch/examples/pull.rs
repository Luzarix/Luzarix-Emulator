// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Installs every pack of a source's newest release, as `luzd` does: the check of a release before its upload
//! (`tools/release/make_assets.py check`).
//!
//! `pull <source> <target folder> <trusted key>...` → `<target>/images/<id>/`, `<target>/runtime-packs/<version>/`.
#![allow(clippy::print_stderr)]

use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use luz_fetch::Fetcher;
use luz_fetch::error::Result;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, target, keys @ ..] = args.as_slice() else {
        eprintln!("usage: pull <source> <target folder> <trusted key>...");
        return ExitCode::from(2);
    };
    match pull(source, Path::new(target), keys) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn pull(source: &str, target: &Path, keys: &[String]) -> Result<()> {
    let fetcher = Fetcher::new(source, keys)?;
    let catalog = fetcher.catalog()?;
    for item in &catalog.doc.items {
        let folder = if item.kind == "image" {
            target.join("images").join(&item.id)
        } else {
            target.join("runtime-packs").join(&item.version)
        };
        let never = AtomicBool::new(false);
        fetcher.pull(&catalog, item, &folder, &never, &mut |_, _, _| {})?;
        println!("{} {} {}: installed", item.kind, item.id, item.version);
    }
    Ok(())
}
