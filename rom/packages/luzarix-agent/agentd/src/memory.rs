// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Free memory of the guest goes back to the host (stage B1): the board's virtio-balloon device reports free pages, and
//! its driver is a module of the image that nothing else loads. The host also asks an idle device for what it can do
//! without (`memory.give_back`, ADR 0039 and 0054).

use std::ffi::{CStr, c_long};
use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::thread;

use serde_json::json;

use crate::ops::Outcome;

const DEVICES: &str = "/sys/bus/virtio/devices";
const MODULE: &str = "/system/lib/modules/virtio_balloon.ko";
/// The device type of virtio-balloon (virtio 1.2, 5.5).
const BALLOON: u32 = 5;
const NO_PARAMETERS: &CStr = c"";
/// "1": the kernel forgets the file pages it can read again; pages in use by a process and unwritten ones stay.
const DROP_CACHES: &str = "/proc/sys/vm/drop_caches";
/// Takes the pages used least: files are read again when they are needed, the memory of apps is packed into zram.
const RECLAIM: &str = "/sys/fs/cgroup/memory.reclaim";
/// As much of the memory of apps as of files: what an idle app holds is packed to a third.
const RECLAIM_HOW: &str = "swappiness=100";
/// One write takes a part of a second, so a guest that is needed again is not kept waiting.
const RECLAIM_STEP_KB: u64 = 128 * 1024;
/// "1": free pages are moved together. The driver reports whole blocks only.
const COMPACT: &str = "/proc/sys/vm/compact_memory";
/// The first pass leaves holes the second one fills: 462 of 1070 free MiB in whole blocks after one, 808 after two.
const COMPACT_PASSES: usize = 2;

/// Loads the driver when the board has the device and nothing drives it yet.
pub fn start() {
    if !undriven(Path::new(DEVICES)) {
        return;
    }
    match load(Path::new(MODULE)) {
        Ok(()) => eprintln!("luzarix-agentd: free memory is reported to the host"),
        Err(error) => eprintln!("luzarix-agentd: {MODULE}: {error}"),
    }
}

/// One number of `/proc/meminfo` in KiB; `name` with its colon.
pub fn known(name: &str) -> Option<u64> {
    number(&fs::read_to_string("/proc/meminfo").ok()?, name)
}

fn number(meminfo: &str, name: &str) -> Option<u64> {
    let line = meminfo.lines().find_map(|line| line.strip_prefix(name))?;
    line.trim().trim_end_matches("kB").trim().parse().ok()
}

/// `memory.give_back`: the file cache becomes free memory, and so do pages of apps that were not used lately, packed.
/// No app is closed; what is needed again is read or unpacked again.
pub fn give_back() -> Outcome {
    let free = || known("MemFree:").unwrap_or(0);
    let before = free();
    fs::write(DROP_CACHES, "1").map_err(|error| ("internal_error", format!("{DROP_CACHES}: {error}")))?;
    reclaim(reclaimable_kb(known("MemTotal:").unwrap_or(0)), |step| fs::write(RECLAIM, step));
    let freed = free().saturating_sub(before);
    // The host's next call would wait for the answer.
    thread::spawn(|| {
        for _ in 0..COMPACT_PASSES {
            if let Err(error) = fs::write(COMPACT, "1") {
                eprintln!("luzarix-agentd: {COMPACT}: {error}");
            }
        }
    });
    Ok(json!({"freed_kb": freed}))
}

/// How much is asked of a guest with `total_kb` of memory: three fifths. What Android uses all the time stays.
fn reclaimable_kb(total_kb: u64) -> u64 {
    total_kb / 5 * 3
}

/// Has the kernel take `kb` in steps, until it finds no more; `write` gives it one step. A kernel without the file or
/// the word for how refuses the first step: then the file cache was all.
fn reclaim(kb: u64, mut write: impl FnMut(String) -> io::Result<()>) -> u64 {
    let mut steps = 0;
    while steps * RECLAIM_STEP_KB < kb && write(format!("{RECLAIM_STEP_KB}K {RECLAIM_HOW}")).is_ok() {
        steps += 1;
    }
    steps * RECLAIM_STEP_KB
}

/// Whether `devices` has a balloon without a driver.
fn undriven(devices: &Path) -> bool {
    let Ok(entries) = fs::read_dir(devices) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let kind = fs::read_to_string(entry.path().join("device")).unwrap_or_default();
        let kind = u32::from_str_radix(kind.trim().trim_start_matches("0x"), 16);
        kind == Ok(BALLOON) && !entry.path().join("driver").exists()
    })
}

fn load(module: &Path) -> io::Result<()> {
    let file = File::open(module)?;
    let flags: c_long = 0;
    // SAFETY: an open file and a C string that outlive the call; the kernel checks the module and its signature.
    let result = unsafe { libc::syscall(libc::SYS_finit_module, file.as_raw_fd(), NO_PARAMETERS.as_ptr(), flags) };
    let error = io::Error::last_os_error();
    // EEXIST: loaded in the meantime.
    if result == 0 || error.raw_os_error() == Some(libc::EEXIST) { Ok(()) } else { Err(error) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_balloon_without_a_driver_needs_the_module() {
        let devices = std::env::temp_dir().join(format!("luzarix-balloon-{}", std::process::id()));
        let add = |name: &str, kind: &str| {
            fs::create_dir_all(devices.join(name)).unwrap();
            fs::write(devices.join(name).join("device"), kind).unwrap();
        };
        assert!(!undriven(&devices), "no virtio bus");
        add("virtio0", "0x0002\n");
        assert!(!undriven(&devices));
        add("virtio1", "0x0005\n");
        assert!(undriven(&devices));
        fs::create_dir(devices.join("virtio1/driver")).unwrap();
        assert!(!undriven(&devices));
        fs::remove_dir_all(devices).unwrap();
    }

    #[test]
    fn memory_is_taken_in_steps_until_there_is_no_more() {
        let asked = reclaimable_kb(2_027_520);
        assert_eq!(asked, 1_216_512);
        let mut steps = Vec::new();
        let taken = reclaim(asked, |step| {
            steps.push(step);
            if steps.len() < 4 { Ok(()) } else { Err(io::Error::from_raw_os_error(libc::EAGAIN)) }
        });
        assert_eq!((taken, steps.len()), (3 * RECLAIM_STEP_KB, 4));
        assert_eq!(steps[0], "131072K swappiness=100");
        assert_eq!(reclaim(asked, |_| Ok(())), 10 * RECLAIM_STEP_KB);
        assert_eq!(reclaim(asked, |_| Err(io::ErrorKind::NotFound.into())), 0);
    }

    #[test]
    fn a_number_of_meminfo_is_read_by_its_whole_name() {
        let text = "MemTotal:        2027520 kB\nMemFree:          101376 kB\nSwapFree: x kB\n";
        assert_eq!(number(text, "MemFree:"), Some(101_376));
        assert_eq!(number(text, "Mem:"), None);
        assert_eq!(number(text, "SwapFree:"), None);
    }

    #[test]
    fn a_module_that_is_not_there_is_an_error() {
        assert_eq!(load(Path::new("/no/such.ko")).unwrap_err().kind(), io::ErrorKind::NotFound);
    }
}
