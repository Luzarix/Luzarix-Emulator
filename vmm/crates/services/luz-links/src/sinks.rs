// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Guest-initiated vsock services: the lights server the lights HAL needs (system_server waits for `ILights`)
//! and the tombstone receiver. crosvm maps guest port P to `\\.\pipe\<guid>\vsock-P`, which the host serves.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use luz_platform::pipe::PipeListener;

/// The guest ports of the board (`assemble.py`).
pub const LIGHTS_PORT: u32 = 6900;
pub const TOMBSTONE_PORT: u32 = 6600;
const RETRY: Duration = Duration::from_secs(1);
/// What one run of a device may leave: a guest gone wrong must not fill the computer's disk.
const LARGEST_FILE: usize = 16 * 1024 * 1024;
const MOST_FILES: u64 = 500;

/// Serves the lights port (read and dropped) and the tombstone port (each connection one file in
/// `tombstones`, created now) on threads of their own.
pub fn start(
    pipe_prefix: &str,
    lights_port: u32,
    tombstone_port: u32,
    tombstones: &Path,
) -> io::Result<Vec<JoinHandle<()>>> {
    std::fs::create_dir_all(tombstones)?;
    let mut threads = Vec::new();
    for (port, folder) in [
        (lights_port, None),
        (tombstone_port, Some(tombstones.to_path_buf())),
    ] {
        let name = format!(r"\\.\pipe\{pipe_prefix}\vsock-{port}");
        threads.push(
            thread::Builder::new()
                .name(format!("vsock-{port}"))
                .spawn(move || listen(&name, folder.as_deref()))?,
        );
    }
    Ok(threads)
}

/// The file of the `index`th tombstone connection of this run at `unix_s`.
pub fn tombstone_file(folder: &Path, unix_s: u64, index: u64) -> PathBuf {
    folder.join(format!("tombstone-{unix_s}-{index}.txt"))
}

fn listen(name: &str, folder: Option<&Path>) {
    let mut listener = loop {
        match PipeListener::bind(name) {
            Ok(listener) => break listener,
            Err(_) => thread::sleep(RETRY),
        }
    };
    let mut index = 0;
    loop {
        let Ok(stream) = listener.accept() else {
            thread::sleep(RETRY);
            continue;
        };
        let target = folder.filter(|_| index < MOST_FILES).map(|folder| {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            tombstone_file(folder, now, index)
        });
        index += 1;
        let _ = thread::Builder::new()
            .name("vsock-drain".to_string())
            .spawn(move || {
                // The writer lives as long as the reader: the pipe closes when both are gone.
                if let Ok((reader, _writer)) = stream.split() {
                    drain(reader, target.as_deref());
                }
            });
    }
}

/// Reads `reader` to its end into `target` (created first, at most [`LARGEST_FILE`]), or into nothing.
pub fn drain(mut reader: impl Read, target: Option<&Path>) {
    let mut sink = target.and_then(|path| File::create(path).ok());
    let mut buffer = vec![0u8; 64 * 1024];
    let mut left = LARGEST_FILE;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(count) => {
                if let Some(file) = sink.as_mut() {
                    let kept = count.min(left);
                    let _ = file.write_all(&buffer[..kept]);
                    left -= kept;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tombstone_connection_is_one_file() {
        let folder = std::env::temp_dir().join(format!("luz-links-sinks-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = tombstone_file(&folder, 1_766_000_000, 3);
        assert!(path.ends_with("tombstone-1766000000-3.txt"));
        drain(&b">>> /system/bin/x <<<\n"[..], Some(&path));
        assert_eq!(std::fs::read(&path).unwrap(), b">>> /system/bin/x <<<\n");
        drain(&b""[..], Some(&folder.join("empty.txt")));
        assert_eq!(std::fs::read(folder.join("empty.txt")).unwrap(), b"");
        drain(&b"lights"[..], None);
        let endless = io::repeat(b'x').take(LARGEST_FILE as u64 + 100_000);
        drain(endless, Some(&path));
        assert_eq!(std::fs::metadata(&path).unwrap().len(), LARGEST_FILE as u64);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
