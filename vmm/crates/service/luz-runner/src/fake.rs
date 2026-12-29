// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A runtime without VMs for tests of the service and its clients (feature `fake`): each launched device is an
//! in-process LVMP server that boots in a moment, answers a few methods and ends on `vm.shutdown` or a kill. A device
//! whose folder holds `fake-gpu-loss` loses the GPU after its boot (ADR 0021): the file goes, `exit.json` comes;
//! `fake-vm-failure` ends it by a failure and `fake-android-off` by Android switching itself off; with `fake-frozen`
//! its health report says `not_responding` (ADR 0046). An image whose folder holds `fake-start` starts as that file says:
//! `never` boots, `fails` while booting (`crashes` does, with `exit.json`), stays `busy` (its log grows) for two seconds
//! from the boot, is `stuck` when it should power off, or stays `unsaved` when it should be suspended;
//! one that `sounds` plays a tone, the others give no sound.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::proxy_check::Question;
use crate::runtime::{DEVICE_LOG, Launch, Runtime, SnapshotAction};
use crate::settling::Settling;
use luz_api::types::host::{GpuTier, HostGpu};
use luz_api::types::session::Problem;
use luz_api::types::snapshots::SnapshotInfo;
use luz_platform::pipe::{PipeListener, PipeWriter};
use serde_json::{Value, json};

#[path = "fake_proxy.rs"]
mod proxy;
#[path = "fake_snapshots.rs"]
mod snapshots;
pub use proxy::{PROXY_FILE, PROXY_REFUSED_FILE};

type Shared = Arc<Mutex<PipeWriter>>;
type Running = Arc<Mutex<HashMap<u32, Option<Shared>>>>;
/// The file a test puts into a device folder to make that device lose the GPU after its boot.
pub const GPU_LOSS_FILE: &str = "fake-gpu-loss";
/// The file a test puts into a device folder to make that device's virtual machine fail after its boot (ADR 0046).
pub const VM_FAILURE_FILE: &str = "fake-vm-failure";
/// The file a test puts into a device folder to make that device's runtime end without a word after its boot.
pub const RUNTIME_CRASH_FILE: &str = "fake-runtime-crash";
/// The file a test puts into a device folder to make Android switch that device off after its boot.
pub const ANDROID_OFF_FILE: &str = "fake-android-off";
/// The file a test puts into a device folder to make that device report that it does not respond.
pub const FROZEN_FILE: &str = "fake-frozen";
/// The file a test puts into an image folder to choose how devices of the image start.
pub const START_FILE: &str = "fake-start";
/// A device's disk; its content names the device that made it.
pub const DISK: &str = "os_disk.img";
/// How long a `busy` device logs.
const BUSY: Duration = Duration::from_secs(2);
/// The marker of a copied disk.
pub const IDENTITY_RESET: &str = "identity-reset";

#[derive(Default)]
pub struct FakeRuntime {
    tag: String,
    next_pid: AtomicU32,
    /// pid → the device's writer while it runs.
    running: Running,
}

impl FakeRuntime {
    pub fn new(tag: &str) -> FakeRuntime {
        FakeRuntime {
            tag: tag.into(),
            next_pid: AtomicU32::new(1000),
            ..FakeRuntime::default()
        }
    }
}

/// The control channel of a new run. The end of a real runtime closes its pipes; here the threads of the run before still
/// hold them for a moment.
fn bind(name: &str) -> io::Result<PipeListener> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match PipeListener::bind(name) {
            Err(error) if error.kind() == io::ErrorKind::AddrInUse && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10));
            }
            made => return made,
        }
    }
}

impl Runtime for FakeRuntime {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn problems(&self) -> Vec<Problem> {
        Vec::new()
    }

    fn launch(&self, launch: &Launch) -> Result<u32, String> {
        let pid = self.next_pid.fetch_add(1, Ordering::Relaxed);
        let mut listener = bind(&self.endpoint(&launch.record.id)).map_err(|e| e.to_string())?;
        let disk = launch.device_dir.join(DISK);
        if !disk.exists() {
            std::fs::write(disk, &launch.record.id).map_err(|e| e.to_string())?;
        }
        proxy::started(&launch.device_dir, launch.proxy.as_deref()).map_err(|e| e.to_string())?;
        self.running.lock().expect("fake runtime").insert(pid, None);
        let running = self.running.clone();
        let device = Device {
            pid,
            dir: launch.device_dir.clone(),
            running: running.clone(),
            start: std::fs::read_to_string(launch.image.path.join(START_FILE)).unwrap_or_default(),
            resumed: snapshots::resume(&launch.device_dir, launch.cold),
        };
        thread::spawn(move || {
            let Ok(stream) = listener.accept() else {
                return;
            };
            let (reader, writer) = stream.split().expect("fake runtime");
            let writer = Arc::new(Mutex::new(writer));
            running
                .lock()
                .expect("fake runtime")
                .insert(pid, Some(writer.clone()));
            serve_device(BufReader::new(reader), &writer, &device);
            running.lock().expect("fake runtime").remove(&pid);
        });
        Ok(pid)
    }

    fn alive(&self, pid: u32) -> bool {
        self.running
            .lock()
            .expect("fake runtime")
            .contains_key(&pid)
    }

    fn kill(&self, pid: u32) {
        if let Some(Some(writer)) = self.running.lock().expect("fake runtime").remove(&pid) {
            writer.lock().expect("fake runtime").close();
        }
    }

    fn endpoint(&self, device_id: &str) -> String {
        format!(r"\\.\pipe\luz-server-test-{}-{device_id}", self.tag)
    }

    fn last_error(&self, _device_dir: &Path) -> Option<String> {
        None
    }

    fn clone_disks(&self, source_dir: &Path, target_dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(target_dir).map_err(|e| e.to_string())?;
        if source_dir.join(DISK).is_file() {
            std::fs::copy(source_dir.join(DISK), target_dir.join(DISK))
                .and_then(|_| std::fs::write(target_dir.join(IDENTITY_RESET), "clone"))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn snapshot(
        &self,
        action: SnapshotAction,
        device_dir: &Path,
        name: &str,
    ) -> Result<SnapshotInfo, String> {
        snapshots::act(action, device_dir, name).map_err(|error| error.to_string())
    }

    /// A byte per millisecond since the log was made, for [`BUSY`]: a slow disk or host never makes it look quiet.
    fn logged(&self, device_dir: &Path) -> u64 {
        let made = std::fs::metadata(device_dir.join(DEVICE_LOG)).and_then(|meta| meta.modified());
        let age = made.map_or(Duration::ZERO, |at| at.elapsed().unwrap_or_default());
        age.min(BUSY).as_millis() as u64
    }

    fn settling(&self) -> Settling {
        Settling {
            at_least: Duration::from_millis(100),
            window: Duration::from_millis(100),
            quiet_bytes: 10,
            at_most: Duration::from_secs(30),
            power_off: Duration::from_secs(15),
        }
    }

    fn graphics_check(&self, _refresh: bool) -> Result<HostGpu, String> {
        Ok(HostGpu {
            tier: GpuTier::Software,
            reason: "no hardware GPU with Vulkan".into(),
            gpus: Vec::new(),
            chosen: None,
            probe: None,
            memory: None,
        })
    }

    fn check_proxy(&self, question: &Question) -> proxy::Found {
        proxy::check(question)
    }
}

fn send(writer: &Mutex<PipeWriter>, message: &Value) {
    let mut line = message.to_string();
    line.push('\n');
    let _ = writer
        .lock()
        .expect("fake runtime")
        .write_all(line.as_bytes());
}

/// What a fake device knows about itself.
#[derive(Clone)]
struct Device {
    pid: u32,
    dir: PathBuf,
    running: Running,
    start: String,
    /// It was suspended, and this start goes on from there.
    resumed: bool,
}

fn serve_device(
    mut reader: BufReader<luz_platform::pipe::PipeReader>,
    writer: &Arc<Mutex<PipeWriter>>,
    device: &Device,
) {
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
        let request: Value = serde_json::from_str(&line).expect("fake runtime");
        line.clear();
        let result = match request["method"].as_str().expect("fake runtime") {
            "session.hello" => {
                json!({ "version": "1.4", "server": "fake", "board": "fake", "arch": "x86_64", "methods": [], "events": [] })
            }
            "vm.status" if device.resumed => json!({ "boot_completed": true,
                "restored": { "resumed": true, "ready_ms": 900 } }),
            "snapshot.save" => {
                let name = request["params"]["name"].as_str().expect("a name");
                json!(snapshots::save(&device.dir, Some(name)).expect("a snapshot"))
            }
            "vm.suspend" if device.start == "unsaved" => {
                send(writer, &snapshots::refusal(&request["id"]));
                continue;
            }
            "vm.status" => json!({ "boot_completed": false, "graphics": {
                "requested": "auto", "mode": "guest-cpu", "reason": "the GPU check failed",
                "fallback": "gfxstream could not start on the GPU" } }),
            "vm.shutdown" if device.start == "stuck" => json!({}),
            "net.proxy.set" => {
                send(writer, &proxy::set(&device.dir, &request));
                continue;
            }
            "vm.shutdown" | "vm.kill" | "vm.suspend" => {
                if request["method"] == "vm.suspend" {
                    snapshots::save(&device.dir, None).expect("a state");
                }
                send(
                    writer,
                    &json!({ "jsonrpc": "2.0", "id": request["id"], "result": {} }),
                );
                send(
                    writer,
                    &json!({ "jsonrpc": "2.0", "method": "vm.state_changed", "params": { "state": "stopped" } }),
                );
                return;
            }
            "audio.listen" if device.start != "sounds" => {
                let error = json!({ "code": -32000, "message": "the sound is switched off", "data": { "kind": "not_supported", "retryable": false } });
                let answer = json!({ "jsonrpc": "2.0", "id": request["id"], "error": error });
                send(writer, &answer);
                continue;
            }
            "audio.listen" => json!({ "endpoint": r"\\.\pipe\luz-fake-sound", "rate": 48_000,
                "channels": 2, "block_frames": 480 }),
            _ => json!({}),
        };
        send(
            writer,
            &json!({ "jsonrpc": "2.0", "id": request["id"], "result": result }),
        );
        if request["method"] == "vm.status" && !device.resumed {
            boot(writer.clone(), device.clone());
        }
    }
}

#[path = "fake_boot.rs"]
mod start;
use start::boot;
