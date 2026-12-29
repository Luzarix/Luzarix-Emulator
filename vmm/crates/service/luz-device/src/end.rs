// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The end of a device run: a lost GPU (`exit.json`, ADR 0021), a GPU that did not start (ADR 0018), an end nobody
//! asked for, which is told with its reason, or the VM's own end. `exit.json` says each of them.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use luz_control::protocol::Event;
use luz_control::protocol::types::vm::{StateChange, VmState};

use crate::crosvm_log;
use crate::device::Device;
use crate::drawing::GraphicsPolicy;
use crate::exit::ExitReport;
use crate::vm::CROSVM_LOG;

/// A VM that ends on its own this soon, before Android booted, with a GPU error in its log failed on the GPU path.
const GPU_FAILURE_WINDOW: Duration = Duration::from_secs(120);
/// Exit codes of crosvm's main process for what the guest did (`CommandStatus` in its `main.rs`).
const RESTARTED: u32 = 32;
const GUEST_PANIC: u32 = 34;

/// Reports how crosvm ended with `code`; the runtime's exit code.
pub(crate) fn report(
    device: &Device,
    graphics: &dyn GraphicsPolicy,
    vm_started: Instant,
    code: i32,
) -> i32 {
    let lost = if device.stopping() {
        None
    } else {
        crosvm_log::gpu_lost(&device.spec.file(CROSVM_LOG))
    };
    let booted = device.console.booted();
    if let Some(lost) = &lost {
        let _ = ExitReport::gpu_lost(lost, booted).write(&device.spec.device_dir);
        stopped(device, Some("gpu_lost"));
        let incidents = graphics.record_loss(&device.spec, &device.drawing);
        device.log.info(&format!(
            "graphics: the host GPU was lost ({lost}); incident {incidents} in 30 minutes"
        ));
        let _ = writeln!(std::io::stderr(), "the graphics card was reset: {lost}");
    } else {
        let _ = ExitReport::stopped(booted).write(&device.spec.device_dir);
        stopped(device, None);
    }
    device.log.info(&format!("crosvm exited with {code}"));
    let unasked = (lost.is_none() && !device.stopping())
        .then(|| {
            unasked(
                &device.spec.file(CROSVM_LOG),
                code,
                booted,
                device.process.crash(),
            )
        })
        .flatten();
    if let Some((why, failed)) = unasked {
        device.log.error(&why);
        // `runtime.err` and `exit.json`: the service tells the user, the latter also of a device that had booted.
        let _ = writeln!(std::io::stderr(), "{why}");
        let report = if failed {
            ExitReport::vm_failed(&why, booted)
        } else {
            ExitReport::vm_ended(&why, booted)
        };
        let _ = report.write(&device.spec.device_dir);
    }
    if lost.is_none() && !booted && !device.stopping() && vm_started.elapsed() < GPU_FAILURE_WINDOW
    {
        gpu_failure(device, graphics, code);
    }
    if code == 0 || code == 1 { 0 } else { code }
}

/// Why the VM ended although nobody asked it to, for people; `None` when a running Android powered off or restarted.
/// `crash`: what crosvm's record of a crash says. The flag says whether it was a failure (ADR 0046): Android
/// switching itself off or restarting itself is none.
fn unasked(log: &Path, code: i32, booted: bool, crash: Option<String>) -> Option<(String, bool)> {
    // The broker's own code packs the one of its process with other bits: the process's says more.
    let failed = if code == 0 {
        None
    } else {
        crosvm_log::failed_child(log)
    };
    let by_android = code == 0 || failed.as_ref().is_some_and(|(_, code)| *code == RESTARTED);
    if booted && by_android {
        return None;
    }
    let when = if booted {
        ""
    } else {
        " before Android had started"
    };
    let ended = match failed {
        _ if crash.is_some() => crash.unwrap_or_default(),
        Some((_, RESTARTED)) => "Android restarted it (see serial.log)".into(),
        Some((_, GUEST_PANIC)) => "Android's kernel stopped with a panic (see serial.log)".into(),
        Some((name, child)) => format!("crosvm's process {name} ended with {}", meaning(child)),
        None if code == 0 => "Android switched it off (see serial.log)".into(),
        None => format!("crosvm ended with {}", meaning(code.cast_unsigned())),
    };
    let error = crosvm_log::last_error(log)
        .map(|line| format!("; the last error in crosvm.log: {line}"))
        .unwrap_or_default();
    let why = format!("the virtual machine ended on its own{when}: {ended}{error}");
    Some((why, !by_android))
}

/// An exit code as Windows names it, with the ones that say something put into words.
fn meaning(code: u32) -> String {
    let words = match code {
        0xc000_0005 => " (it crashed: a wrong memory access)",
        0xc000_0017 | 0xc000_012d => " (not enough memory)",
        0xc000_0409 => " (it crashed: it stopped itself)",
        _ if code < 0x1_0000 => return format!("code {code}"),
        _ => "",
    };
    format!("code {code:#010x}{words}")
}

fn stopped(device: &Device, reason: Option<&str>) {
    device.notifier.notify(Event::VmStateChanged(StateChange {
        state: VmState::Stopped,
        reason: reason.map(String::from),
    }));
}

fn gpu_failure(device: &Device, graphics: &dyn GraphicsPolicy, code: i32) {
    if let Some(cause) = crosvm_log::gpu_error(&device.spec.file(CROSVM_LOG)) {
        let detail = format!("crosvm ended with code {code}: {cause}");
        graphics.record_failure(&device.spec, &device.drawing, &detail);
        device.log.info(&format!(
            "graphics: the GPU start failed ({cause}); `auto` uses the processor from now on"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_end_nobody_asked_for_has_a_reason() {
        let dir = std::env::temp_dir().join(format!("luz-end-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join(CROSVM_LOG);
        let begin = "the virtual machine ended on its own";
        let early = |what: &str| {
            let why = format!("{begin} before Android had started: {what}");
            Some((why, false))
        };
        assert_eq!(
            unasked(&log, 0, true, None),
            None,
            "Android was powered off"
        );
        assert_eq!(
            unasked(&log, 0, false, None),
            early("Android switched it off (see serial.log)")
        );
        assert_eq!(
            unasked(&log, 7, true, None),
            Some((format!("{begin}: crosvm ended with code 7"), true))
        );
        let ended = |code: &str| {
            let line = format!("x broker: child (type Main) exited exit code: 1 = {code}\n");
            std::fs::write(&log, line + "[t ERROR base] no memory\n").unwrap();
        };
        ended("0x00000020");
        assert_eq!(
            unasked(&log, 0x2080_0020, true, None),
            None,
            "Android restarted"
        );
        let (restarted, failed) = unasked(&log, 0x2080_0020, false, None).unwrap();
        assert!(!failed, "Android restarting itself is no failure");
        assert!(restarted.contains("Android restarted it"), "{restarted}");
        ended("0x00000022");
        let (panicked, failed) = unasked(&log, 0x2080_0022, true, None).unwrap();
        assert!(failed);
        assert!(
            panicked.contains("kernel stopped with a panic"),
            "{panicked}"
        );
        ended("0xc0000005");
        let crash = "crosvm run-main (pid 7) crashed: 0xc0000005 at crosvm.exe+0x10 reading 0x0";
        let (why, _) = unasked(&log, -528_482_299, true, Some(crash.into())).unwrap();
        assert!(why.starts_with(&format!("{begin}: {crash}")), "{why}");
        let (why, _) = unasked(&log, -528_482_299, false, None).unwrap();
        assert!(
            why.contains("process Main ended with code 0xc0000005 (it crashed"),
            "{why}"
        );
        assert!(
            why.ends_with("the last error in crosvm.log: no memory"),
            "{why}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
