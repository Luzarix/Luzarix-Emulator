// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The example of an own image (`docs/examples/recipe`), written by `luzctl image recipe init` and by the Manager.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// The recipe's own file; the others are what it names.
pub const RECIPE: &str = "recipe.json";

const FILES: [(&str, &str); 4] = [
    (
        RECIPE,
        include_str!("../../../../../docs/examples/recipe/recipe.json"),
    ),
    (
        "files/welcome.txt",
        include_str!("../../../../../docs/examples/recipe/files/welcome.txt"),
    ),
    (
        "files/hello.sh",
        include_str!("../../../../../docs/examples/recipe/files/hello.sh"),
    ),
    (
        "scripts/first-start.sh",
        include_str!("../../../../../docs/examples/recipe/scripts/first-start.sh"),
    ),
];

/// Writes the example into `folder`, which is made when it is not there. `AlreadyExists` when it has one of the files:
/// nothing is written then.
pub fn write(folder: &Path) -> io::Result<()> {
    let named = |path: &Path, kind: io::ErrorKind, reason: &str| {
        io::Error::new(kind, format!("{}: {reason}", path.display()))
    };
    for (name, _) in FILES {
        let path = folder.join(name);
        if path.symlink_metadata().is_ok() {
            return Err(named(
                &path,
                io::ErrorKind::AlreadyExists,
                "is there already",
            ));
        }
    }
    for (name, text) in FILES {
        let path = folder.join(name);
        write_one(&path, text).map_err(|error| named(&path, error.kind(), &error.to_string()))?;
    }
    Ok(())
}

fn write_one(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_is_written_once() {
        let root = std::env::temp_dir().join(format!("luz-example-{}", std::process::id()));
        let folder = root.join("my image");
        write(&folder).unwrap();
        for (name, text) in FILES {
            assert_eq!(fs::read_to_string(folder.join(name)).unwrap(), text);
            assert!(!text.contains('\r'), "{name}: a script of the device");
        }
        fs::remove_file(folder.join(RECIPE)).unwrap();
        let refused = write(&folder).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
        assert!(!folder.join(RECIPE).exists(), "nothing half written");
        fs::remove_dir_all(&root).unwrap();
    }
}
