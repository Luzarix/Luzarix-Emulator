// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The two halves of a result, opened: the board of the base and the user's system image.

use std::path::Path;

use super::check::{self, System};
use super::disk;
use super::facts::Vendor;
use super::{Base, PRODUCT, SYSTEM_EXT};
use crate::files::{Files, Kind};
use crate::partitions::{self, Partition};
use crate::raw::RawImage;
use crate::source::RUNTIME_FILES;
use crate::tables::Tables;

/// The folder of `metadata` in the root: a partition of the board, mounted before the others.
const METADATA: &str = "metadata";

/// The base's `super.img`, opened.
pub struct Board {
    pub image: RawImage,
    pub tables: Tables,
    partitions: Vec<Partition>,
}

impl Board {
    pub fn open(base: &Base) -> Result<Board, String> {
        let missing = RUNTIME_FILES
            .iter()
            .find(|name| !base.dir.join(name).is_file());
        if let Some(name) = missing {
            return Err(format!("the base `{}` has no {name}", base.id));
        }
        let failed = |e: std::io::Error| format!("the base's super.img: {e}");
        let mut image = RawImage::open(&base.dir.join("img/super.img")).map_err(failed)?;
        let tables = Tables::read(&mut image).map_err(failed)?;
        let partitions = partitions::read(&mut image).map_err(failed)?;
        Ok(Board {
            image,
            tables,
            partitions,
        })
    }

    fn files(&mut self, partition: &str) -> Result<Option<Files<'_>>, String> {
        let Some(found) = partitions::find(&self.partitions, partition) else {
            return Ok(None);
        };
        let files = Files::open(&mut self.image, found);
        let files = files.map_err(|e| format!("the base's {partition}: {e}"))?;
        Ok(Some(files))
    }

    fn vendor(&mut self) -> Result<Vendor, String> {
        let mut files = self.files("vendor")?.ok_or("the base has no vendor part")?;
        Vendor::read(&mut files).map_err(|e| format!("the base's vendor part: {e}"))
    }
}

/// The user's system image, opened and checked.
pub struct Given {
    pub image: RawImage,
    pub facts: System,
}

impl Given {
    pub fn open(path: &Path, board: &mut Board) -> Result<Given, String> {
        let vendor = board.vendor()?;
        let mut mounts = disk::mounted(&board.tables, &[PRODUCT, SYSTEM_EXT]);
        mounts.push(METADATA.into());
        let mut image = RawImage::open(path).map_err(|e| e.to_string())?;
        if Tables::read(&mut image).is_ok() {
            return Err("a super.img with all partitions, not the system partition alone".into());
        }
        let whole = Partition::alone("system", &image);
        let mut files = Files::open(&mut image, &whole).map_err(|e| e.to_string())?;
        if files.bytes() > whole.bytes() {
            return Err(format!(
                "the file is cut short: {} of {} bytes",
                whole.bytes(),
                files.bytes()
            ));
        }
        let facts = check::check(&mut files, &vendor, &mounts)?;
        Ok(Given { image, facts })
    }

    /// The base's partitions the image brings itself.
    pub fn own(&self) -> Vec<&'static str> {
        let own = [
            (PRODUCT, self.facts.product),
            (SYSTEM_EXT, self.facts.system_ext),
        ];
        let own = own.into_iter().filter(|(_, own)| *own);
        own.map(|(name, _)| name).collect()
    }

    /// Whether the result has the file `path` in `partition`, from the image or from the base.
    pub fn has(&mut self, board: &mut Board, partition: &str, path: &str) -> Result<bool, String> {
        let failed = |e: std::io::Error| format!("/{partition}/{path}: {e}");
        let found = if self.own().contains(&partition) {
            let whole = Partition::alone("system", &self.image);
            let mut files = Files::open(&mut self.image, &whole).map_err(failed)?;
            files.look(&format!("system/{partition}/{path}"))
        } else {
            let Some(mut files) = board.files(partition)? else {
                return Ok(false);
            };
            files.look(path)
        };
        Ok(found.map_err(failed)? == Some(Kind::File))
    }

    /// What a user of the result should know.
    pub fn notes(&self, base: &Base, has_agent: bool) -> Vec<String> {
        let mut notes = Vec::new();
        if !has_agent {
            notes.push(
                "without the agent of this project: no clipboard, no apps and files by dropping, text only in the \
                 letters of a US keyboard, no layers, no root switch, no copies of a device and no prepared start"
                    .into(),
            );
        }
        let own = self.own();
        for part in [PRODUCT, SYSTEM_EXT] {
            if !own.contains(&part) {
                notes.push(format!(
                    "the system brings no {part} of its own: the one of {} is used, made for another system",
                    base.id
                ));
            }
        }
        if !self.facts.debuggable {
            notes.push(
                "a build for users: no root, and ADB works after it is switched on in Android's settings and this \
                 computer is allowed on the screen"
                    .into(),
            );
        }
        notes
    }
}
