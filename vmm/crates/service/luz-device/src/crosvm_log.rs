// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What crosvm's log says about the GPU path (ADR 0018, 0021) and about an end
//! nobody asked for.

use std::path::Path;

use luz_platform::log_file;

/// Lines at the end of `crosvm.log` that can hold the cause of a lost GPU.
const GPU_LOST_TAIL: usize = 400;
/// How much of the end of the log is looked at.
const READ_BYTES: u64 = 8 << 20;
const LINE_LIMIT: usize = 300;
const GPU_WORDS: &[&str] = &["gfxstream", "rutabaga", "vulkan", "virtio_gpu", "vk_error"];
const ERROR_WORDS: &[&str] = &["error", "panick", "fatal", "abort"];
/// gfxstream ends with "Encountered device lost." (its Windows build) or a failed `VK_CHECK`; Direct3D's
/// device-removed codes come from the texture path.
const GPU_LOST: &[&str] = &[
    "Encountered device lost",
    "VK_ERROR_DEVICE_LOST",
    "DXGI_ERROR_DEVICE_REMOVED",
    "DXGI_ERROR_DEVICE_RESET",
    "DXGI_ERROR_DEVICE_HUNG",
];

/// How crosvm's broker notes the end of one of its processes: `broker: child (type Main) exited exit code: 3 = 0x00000003`.
const CHILD: &str = "broker: child (type ";
/// The upper half of the exit codes crosvm chooses itself for its errors.
const OWN_ERROR: u32 = 0xe000;
/// Errors that healthy runs have too, so that none of them is the reason of an end: a connection that one side closed
/// first, an input device nobody feeds, the control channel at the end of crosvm.
const EVERY_RUN: &[&str] = &[
    "over unconnected port",
    "Attempted to close unopened port",
    "resetting connection: Failed to write to pipe",
    "error receiving events for",
    "IO canceled on exit request",
];

fn lines(log: &Path) -> Option<Vec<String>> {
    let data = log_file::end(log, READ_BYTES).ok()?.bytes;
    Some(
        String::from_utf8_lossy(&data)
            .lines()
            .map(str::to_string)
            .collect(),
    )
}

fn clip(line: &str) -> String {
    line.trim().chars().take(LINE_LIMIT).collect()
}

/// `text` without its quoted parts: names (a disk path may hold the word "gpu"), not what failed.
/// An unclosed quote keeps its text, as the pattern `"[^"]*"` of `vm.py` does.
fn unquoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('"') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('"') else {
            break;
        };
        out.push_str(&rest[..open]);
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Whether `text` has the word `gpu` on its own (`\bgpu\b`).
fn has_gpu_word(text: &str) -> bool {
    let bytes = text.as_bytes();
    let word = |at: usize| {
        bytes
            .get(at)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    };
    text.match_indices("gpu")
        .any(|(at, _)| (at == 0 || !word(at - 1)) && !word(at + 3))
}

fn names_gpu(line: &str) -> bool {
    let text = unquoted(line).to_lowercase();
    GPU_WORDS.iter().any(|word| text.contains(word)) || has_gpu_word(&text)
}

fn is_error(line: &str) -> bool {
    let text = line.to_lowercase();
    ERROR_WORDS.iter().any(|word| text.contains(word))
}

/// The last error line of the log that names the GPU path, or `None` (the VM ended for another reason).
pub fn gpu_error(log: &Path) -> Option<String> {
    lines(log)?
        .iter()
        .rev()
        .find(|line| is_error(line) && names_gpu(line))
        .map(|line| clip(line))
}

/// The line at the end of the log that says the host GPU was lost, or `None`.
pub fn gpu_lost(log: &Path) -> Option<String> {
    let lines = lines(log)?;
    let start = lines.len().saturating_sub(GPU_LOST_TAIL);
    lines[start..]
        .iter()
        .rev()
        .find(|line| GPU_LOST.iter().any(|mark| line.contains(mark)))
        .map(|line| clip(line))
}

/// The process of crosvm whose failure ended the VM, as the broker noted it: its name and its exit code. When one
/// crashes, the others notice and end with an error of their own (`0xE000….`), sometimes noted before it: the first one
/// with another code comes before them.
pub fn failed_child(log: &Path) -> Option<(String, u32)> {
    let failed: Vec<(String, u32)> = lines(log)?
        .iter()
        .filter_map(|line| {
            let (name, rest) = line.split_once(CHILD)?.1.split_once(')')?;
            let (_, code) = rest.rsplit_once("= 0x")?;
            let code = u32::from_str_radix(code.trim(), 16).ok()?;
            (code != 0).then(|| (name.to_string(), code))
        })
        .collect();
    let cause = failed.iter().find(|(_, code)| code >> 16 != OWN_ERROR);
    cause.or(failed.first()).cloned()
}

/// The last error crosvm wrote itself, without its time; its summary of exit codes says nothing about the cause, and
/// neither do the lines of [`EVERY_RUN`].
pub fn last_error(log: &Path) -> Option<String> {
    let lines = lines(log)?;
    let line = lines.iter().rev().find(|line| {
        (line.contains("ERROR") || line.contains("panicked at"))
            && !line.contains("exit code:")
            && !EVERY_RUN.iter().any(|usual| line.contains(usual))
    })?;
    let text = match line.split_once("] ") {
        Some((head, text)) if head.starts_with('[') => text,
        _ => line,
    };
    Some(clip(text))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn finds_gpu_errors_but_not_in_quoted_names() {
        assert!(names_gpu(
            "[ERROR] gfxstream: VK_ERROR_OUT_OF_DEVICE_MEMORY"
        ));
        assert!(names_gpu("failed to init gpu device"));
        assert!(!names_gpu("open \"D:/data/gpu/disk.img\" failed"));
        assert!(!names_gpu("gpus are fine"));
        assert!(is_error("thread panicked at"));
    }

    #[test]
    fn reads_the_log() {
        let dir = std::env::temp_dir().join(format!("luz-crosvm-log-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join(CROSVM_LOG_NAME);
        fs::write(&log, "start\n[ERROR rutabaga] context failed\nok\n").unwrap();
        assert_eq!(
            gpu_error(&log).as_deref(),
            Some("[ERROR rutabaga] context failed")
        );
        assert_eq!(gpu_lost(&log), None);
        fs::write(&log, "x\nEncountered device lost.\n").unwrap();
        assert_eq!(gpu_lost(&log).as_deref(), Some("Encountered device lost."));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_what_ended_first_and_the_last_error() {
        let dir = std::env::temp_dir().join(format!("luz-crosvm-end-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join(CROSVM_LOG_NAME);
        let broker = "crosvm::crosvm::sys::windows::broker]";
        let clean = format!(
            "[2026-12-19T16:43:39Z INFO  {broker} broker: child (type Main) exited exit code: 0 = 0x00000000\n"
        );
        fs::write(&log, &clean).unwrap();
        assert_eq!((failed_child(&log), last_error(&log)), (None, None));
        let failed = "[2026-12-19T20:14:46Z ERROR crosvm] exiting with error -536870751: failed to create control server";
        let ended =
            format!("{broker} broker: child (type Main) exited exit code: -536870751 = 0xe00000a1");
        let summary = "[2026-12-19T20:14:52Z ERROR crosvm] exiting with error -524353375: exit code: -524353375 = 0xe0bf00a1";
        fs::write(&log, format!("{clean}{failed}\n{ended}\n{summary}\n")).unwrap();
        assert_eq!(failed_child(&log), Some(("Main".into(), 0xe000_00a1)));
        assert_eq!(
            last_error(&log).as_deref(),
            Some("exiting with error -536870751: failed to create control server")
        );
        let closed = "[2026-12-24T12:09:11Z ERROR vsock] vsock: Guest attempted to send data packet over unconnected port (1), dropping packet";
        fs::write(&log, format!("{failed}\n{closed}\n")).unwrap();
        assert!(last_error(&log).is_some_and(|line| line.contains("control server")));
        fs::write(&log, format!("{closed}\n")).unwrap();
        assert_eq!(last_error(&log), None);
        // Noted first, but only because the crashed one was gone.
        let relay = format!(
            "{broker} broker: child (type Slirp) exited exit code: -536870862 = 0xe0000032"
        );
        let crashed = format!(
            "{broker} broker: child (type Main) exited exit code: -1073741819 = 0xc0000005"
        );
        fs::write(&log, format!("{relay}\n{crashed}\n")).unwrap();
        assert_eq!(failed_child(&log), Some(("Main".into(), 0xc000_0005)));
        fs::remove_dir_all(&dir).unwrap();
    }

    const CROSVM_LOG_NAME: &str = "crosvm.log";
}
