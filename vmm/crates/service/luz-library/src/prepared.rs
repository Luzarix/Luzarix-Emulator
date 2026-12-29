// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Prepared disks (ADR 0029): one per image in `<data>/prepared/<image id>/`, the OS disk of a device that finished
//! its first start and powered off, with `prepared.json` beside it. A new device of the same image starts from a copy.
//! Folders whose name begins with a dot are work under way; what a crash left of them is removed at the next start.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use luz_api::types::images::PreparedDisk;
use luz_config::config::DeviceConfig;
use serde::{Deserialize, Serialize};

use crate::images::Image;
use crate::records::remove_folder;

const RECORD: &str = "prepared.json";
/// The OS disk, named as in a device folder: a copy is made as a clone of the folder.
pub const DISK: &str = "os_disk.img";
/// How long an operation waits for files that a process which just ended, or a virus scanner, still holds.
const HELD_WAIT: Duration = Duration::from_secs(10);
/// Windows' `ERROR_ACCESS_DENIED` (a folder with an open file is renamed) and `ERROR_SHARING_VIOLATION`.
const HELD: [i32; 2] = [5, 32];

/// `prepared.json`: what the disk was made from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub version: String,
    /// When that image was installed: another build under the same version is another image.
    pub image_installed_at_ms: u64,
    pub userdata_mib: u32,
    pub prepared_at_ms: u64,
    pub size_bytes: u64,
}

impl Record {
    /// Whether the disk belongs to `image` as it is installed now.
    fn is_of(&self, image: &Image) -> bool {
        self.version == image.info.version
            && self.image_installed_at_ms == image.info.installed_at_ms
    }

    pub fn info(&self) -> PreparedDisk {
        PreparedDisk {
            prepared_at_ms: self.prepared_at_ms,
            size_bytes: self.size_bytes,
        }
    }
}

/// The prepared disk of an installed image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub record: Record,
    pub folder: PathBuf,
}

impl Prepared {
    /// Whether a device of `config` with `userdata_mib` of user data may start from this disk: its first start would
    /// have done the same work. Layers bring apps of their own, boot properties and kernel parameters may change how
    /// Android sets itself up. `root` and `apps` do not count: every start sets them (ADR 0030, 0051).
    pub fn fits(&self, config: &DeviceConfig, userdata_mib: u32) -> bool {
        self.record.userdata_mib == userdata_mib
            && config.layers.is_empty()
            && config.boot_properties.is_empty()
            && config.kernel.is_none()
    }
}

/// The prepared disk of `image` under `dir`; one of another version or build of it does not count.
pub fn find(dir: &Path, image: &Image) -> Option<Prepared> {
    let folder = dir.join(&image.info.id);
    let record: Record =
        serde_json::from_str(&fs::read_to_string(folder.join(RECORD)).ok()?).ok()?;
    (record.is_of(image) && folder.join(DISK).is_file()).then_some(Prepared { record, folder })
}

/// A folder for work under way: `purpose` and the device id name it.
pub fn work_folder(dir: &Path, purpose: &str, id: &str) -> PathBuf {
    dir.join(format!(".{purpose}-{id}"))
}

/// Makes the device folder `work` the prepared disk of the image `id`, in place of an earlier one: only its OS disk
/// stays, with `record` beside it.
pub fn keep(dir: &Path, id: &str, work: &Path, record: &Record) -> io::Result<()> {
    for entry in fs::read_dir(work)?.flatten() {
        if entry.file_name() == DISK {
            continue;
        }
        if entry.file_type()?.is_dir() {
            remove_folder(&entry.path(), HELD_WAIT)?;
        } else {
            patiently(|| fs::remove_file(entry.path()))?;
        }
    }
    let text = serde_json::to_string_pretty(record).map_err(io::Error::other)?;
    fs::write(work.join(RECORD), text)?;
    remove(dir, id)?;
    place(work, &dir.join(id))
}

/// Renames the finished folder `work` to `target`, which does not exist yet.
pub fn place(work: &Path, target: &Path) -> io::Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    patiently(|| fs::rename(work, target))
}

/// Repeats `action` while something still holds the files, for up to `HELD_WAIT`.
fn patiently(mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let deadline = Instant::now() + HELD_WAIT;
    loop {
        match action() {
            Err(error)
                if cfg!(windows)
                    && error
                        .raw_os_error()
                        .is_some_and(|code| HELD.contains(&code))
                    && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(200));
            }
            other => return other,
        }
    }
}

/// Deletes the prepared disk of the image `id`; fine without one.
pub fn remove(dir: &Path, id: &str) -> io::Result<()> {
    remove_folder(&dir.join(id), HELD_WAIT)
}

/// Deletes a work folder once the processes that used it are gone.
pub fn remove_work(work: &Path) -> io::Result<()> {
    remove_folder(work, HELD_WAIT)
}

/// Work folders an earlier service left, with the device id each one names.
pub fn left_over(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let (_, id) = name.strip_prefix('.')?.split_once('-')?;
            Some((entry.path(), id.to_string()))
        })
        .collect()
}

/// Deletes the prepared disks no image of `images` can use any more.
pub fn remove_unused(dir: &Path, images: &[Image]) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let used = images
            .iter()
            .any(|image| image.info.id == name && find(dir, image).is_some());
        if !name.starts_with('.') && !used {
            let _ = remove(dir, &name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::images;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn folder(name: &str) -> Folder {
        let root = std::env::temp_dir().join(format!("luz-prepared-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join("prepared")).unwrap();
        Folder(root)
    }

    fn image(root: &Path, id: &str, version: &str) -> Image {
        let dir = root.join("images").join(id);
        fs::create_dir_all(&dir).unwrap();
        let pack = format!(
            r#"{{"kind":"image","version":"{version}","platform":{{"arch":"x86_64"}},
            "android":{{"version":"17","api_level":37,"variant":"luz"}},"files":[]}}"#
        );
        fs::write(dir.join("pack.json"), pack).unwrap();
        images::find(&root.join("images"), id).unwrap()
    }

    fn record(image: &Image) -> Record {
        Record {
            version: image.info.version.clone(),
            image_installed_at_ms: image.info.installed_at_ms,
            userdata_mib: 6144,
            prepared_at_ms: 5,
            size_bytes: 4,
        }
    }

    /// Keeps a disk with `content` for `image`, as a preparation does.
    fn prepare(dir: &Path, image: &Image, content: &str) {
        let work = work_folder(dir, "work", "a-1");
        fs::create_dir_all(work.join("cache")).unwrap();
        fs::write(work.join(DISK), content).unwrap();
        fs::write(work.join("network.json"), "{}").unwrap();
        keep(dir, &image.info.id, &work, &record(image)).unwrap();
        assert!(!work.exists());
    }

    #[test]
    fn keeps_only_the_disk_and_replaces_an_earlier_one() {
        let root = folder("keep");
        let dir = root.0.join("prepared");
        let image = image(&root.0, "img", "1");
        assert_eq!(find(&dir, &image), None);
        prepare(&dir, &image, "one");
        prepare(&dir, &image, "two");
        let found = find(&dir, &image).unwrap();
        assert_eq!(fs::read_to_string(found.folder.join(DISK)).unwrap(), "two");
        assert!(
            !found.folder.join("network.json").exists() && !found.folder.join("cache").exists()
        );
        assert_eq!(found.record.info().size_bytes, 4);
        remove(&dir, "img").unwrap();
        remove(&dir, "img").unwrap();
        assert_eq!(find(&dir, &image), None);
    }

    #[test]
    fn another_version_or_build_of_the_image_does_not_count() {
        let root = folder("version");
        let dir = root.0.join("prepared");
        let first = image(&root.0, "img", "1");
        prepare(&dir, &first, "one");
        let mut rebuilt = first.clone();
        rebuilt.info.installed_at_ms += 1;
        assert_eq!(find(&dir, &rebuilt), None);
        remove_unused(&dir, std::slice::from_ref(&first));
        assert!(find(&dir, &first).is_some());
        let second = image(&root.0, "img", "2");
        assert_eq!(find(&dir, &second), None);
        remove_unused(&dir, &[second]);
        assert!(!dir.join("img").exists());
    }

    #[test]
    fn fits_a_device_whose_first_start_does_the_same_work() {
        let root = folder("fits");
        let image = image(&root.0, "img", "1");
        let prepared = Prepared {
            record: record(&image),
            folder: root.0.clone(),
        };
        let fits = |extra: &str, userdata: u32| {
            let text = format!(
                r#"{{"luz_config":"1.3","profile":"testing","image":{{"id":"img"}}{extra}}}"#
            );
            prepared.fits(&serde_json::from_str(&text).unwrap(), userdata)
        };
        assert!(fits("", 6144));
        assert!(fits(
            r#","gpu":{"mode":"gpu"},"network":{"mode":"none"},"display":{"dpi":240},"root":false,"apps":["clock"]"#,
            6144
        ));
        assert!(!fits("", 8192));
        assert!(!fits(r#","layers":["google"]"#, 6144));
        assert!(!fits(
            r#","boot_properties":{"androidboot.fstab_suffix":"cf.ext4.hctr2"}"#,
            6144
        ));
        assert!(!fits(r#","kernel":{"extra_cmdline":["quiet"]}"#, 6144));
    }

    #[test]
    fn work_left_by_an_earlier_service_is_named_by_its_device() {
        let root = folder("left");
        let dir = root.0.join("prepared");
        let id = "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35";
        fs::create_dir_all(work_folder(&dir, "work", id)).unwrap();
        fs::create_dir_all(dir.join("img")).unwrap();
        let left = left_over(&dir);
        assert_eq!(left, [(work_folder(&dir, "work", id), id.to_string())]);
        remove_work(&left[0].0).unwrap();
        assert!(left_over(&dir).is_empty() && dir.join("img").exists());
    }
}
