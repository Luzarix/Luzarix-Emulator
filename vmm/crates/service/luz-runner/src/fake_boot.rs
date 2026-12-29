// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The boot of a fake device and the ends a test asks for with a marker file.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use luz_platform::pipe::PipeWriter;
use serde_json::{Value, json};

use super::{
    ANDROID_OFF_FILE, Device, FROZEN_FILE, GPU_LOSS_FILE, RUNTIME_CRASH_FILE, VM_FAILURE_FILE, send,
};
use crate::runtime::{DEVICE_LOG, EXIT_FILE};

impl Device {
    /// A process of the virtual machine ends with an error.
    fn fail(&self, writer: &Mutex<PipeWriter>, booted: bool) {
        let detail = "crosvm ended with code 7";
        let end = json!({ "reason": "vm_failed", "detail": detail, "booted": booted });
        std::fs::write(self.dir.join(EXIT_FILE), end.to_string()).expect("exit.json");
        self.end(writer, json!({ "state": "stopped" }));
    }

    /// The device ends and says so with `goodbye`. The connection stays: the service leaves once it has read that, and
    /// closing it here would throw away what it has not read yet.
    fn end(&self, writer: &Mutex<PipeWriter>, goodbye: Value) {
        send(
            writer,
            &json!({ "jsonrpc": "2.0", "method": "vm.state_changed", "params": goodbye }),
        );
        self.running.lock().expect("fake runtime").remove(&self.pid);
    }

    /// The runtime ends without a word.
    fn vanish(&self, writer: &Mutex<PipeWriter>) {
        self.running.lock().expect("fake runtime").remove(&self.pid);
        writer.lock().expect("fake runtime").close();
    }
}

/// The boot of a fake device: one progress event, then completed, then one health issue; then the GPU loss when
/// the test asked for it.
pub(super) fn boot(writer: Arc<Mutex<PipeWriter>>, device: Device) {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        let progress =
            json!({ "stage": "zygote", "percent": 45, "elapsed_ms": 100, "expected_ms": 200 });
        send(
            &writer,
            &json!({ "jsonrpc": "2.0", "method": "vm.boot_progress", "params": progress }),
        );
        if device.start == "never" {
            return;
        }
        if device.start == "crashes" {
            device.fail(&writer, false);
            return;
        }
        if device.start == "fails" {
            device.vanish(&writer);
            return;
        }
        thread::sleep(Duration::from_millis(100));
        if device.start == "busy" {
            std::fs::write(device.dir.join(DEVICE_LOG), "").expect("the device's log");
        }
        send(
            &writer,
            &json!({ "jsonrpc": "2.0", "method": "vm.boot_completed", "params": { "boot_ms": 200 } }),
        );
        let issue = json!({ "kind": "anr", "process": "com.example", "reason": "Input dispatching timed out",
            "count": 2, "first_ms": 1, "last_ms": 2 });
        send(
            &writer,
            &json!({ "jsonrpc": "2.0", "method": "vm.health_issue", "params": issue }),
        );
        asked_ends(&writer, &device);
    });
}

/// What a marker file in the device folder asks for after the boot.
fn asked_ends(writer: &Arc<Mutex<PipeWriter>>, device: &Device) {
    if std::fs::remove_file(device.dir.join(FROZEN_FILE)).is_ok() {
        let issue = json!({ "kind": "not_responding", "process": "system", "count": 1,
            "first_ms": 3, "last_ms": 3 });
        send(
            writer,
            &json!({ "jsonrpc": "2.0", "method": "vm.health_issue", "params": issue }),
        );
    }
    if std::fs::remove_file(device.dir.join(VM_FAILURE_FILE)).is_ok() {
        thread::sleep(Duration::from_millis(100));
        device.fail(writer, true);
    }
    if std::fs::remove_file(device.dir.join(RUNTIME_CRASH_FILE)).is_ok() {
        thread::sleep(Duration::from_millis(100));
        device.vanish(writer);
    }
    if std::fs::remove_file(device.dir.join(ANDROID_OFF_FILE)).is_ok() {
        thread::sleep(Duration::from_millis(100));
        device.end(writer, json!({ "state": "stopped" }));
    }
    if std::fs::remove_file(device.dir.join(GPU_LOSS_FILE)).is_ok() {
        thread::sleep(Duration::from_millis(100));
        let end =
            json!({ "reason": "gpu_lost", "detail": "Encountered device lost.", "booted": true });
        std::fs::write(device.dir.join(EXIT_FILE), end.to_string()).expect("exit.json");
        device.end(writer, json!({ "state": "stopped", "reason": "gpu_lost" }));
    }
}
