// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The crosvm process of one device: command line by the board layout (`docs/board.md`), its
//! environment and lifecycle.
//!
//! hvc0 (kernel log) and hvc2 (logcat), which the runtime copies into bounded logs, hvc6 / hvc7 (GNSS), hvc13 (agent
//! key) and hvc18 / hvc19 (sensors) go to named pipes crosvm serves; the rest are sinks. Host-initiated vsock (patch 0003) is opened for adbd and the
//! agent; the goldfish battery (patch 0007) reads the `battery` pipe; scanout frames go to the frame rings `lfr/1`
//! (patch 0009).

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::crash::CrashRecords;
use crate::spec::{DeviceSpec, Graphics};

mod environment;
pub use environment::environment;

const HVC_PORTS: u32 = 20;
const SENSOR_PORTS: [u32; 2] = [18, 19];
const GNSS_PORTS: [u32; 2] = [6, 7];
pub const AGENT_KEY_PORT: u32 = 13;
pub const ADB_GUEST_PORT: u32 = 5555;
pub const AGENT_GUEST_PORT: u32 = 9900;
/// The agent's port for files the host sends (ADR 0032).
pub const TRANSFER_GUEST_PORT: u32 = 9901;
/// The agent's port for what the device's window follows (ADR 0035).
pub const EVENTS_GUEST_PORT: u32 = 9902;
/// The camera HAL of images with the feature `camera_source` (ADR 0038).
pub const CAMERA_GUEST_PORT: u32 = 9903;
const GFXSTREAM_GPU: &str = "context-types=gfxstream-vulkan:gfxstream-composer,egl=true,surfaceless=true,glx=false,gles=false";
pub const CROSVM_LOG: &str = "crosvm.log";
/// The guest's consoles that are logs: the port and the file in the device folder.
pub const GUEST_LOGS: [(u32, &str); 2] = [(0, "kernel.log"), (2, "logcat.log")];
/// The gamepad's pipe, and the file that tells crosvm what the gamepad has.
pub const GAMEPAD: &str = "gamepad";
pub const GAMEPAD_FILE: &str = "gamepad.json";

fn consoles(spec: &DeviceSpec) -> Vec<String> {
    let mut args = Vec::new();
    for index in 0..HVC_PORTS {
        let target = match index {
            _ if GUEST_LOGS.iter().any(|(port, _)| *port == index)
                || SENSOR_PORTS.contains(&index)
                || GNSS_PORTS.contains(&index)
                || index == AGENT_KEY_PORT =>
            {
                format!("type=namedpipe,path={}", spec.pipe(&format!("hvc{index}")))
            }
            _ => "type=sink".into(),
        };
        args.push("--serial".into());
        args.push(format!(
            "{target},hardware=virtio-console,num={}",
            index + 1
        ));
    }
    args
}

/// The `--gpu` value; `auto` must be resolved before.
fn gpu(spec: &DeviceSpec) -> Result<String, String> {
    // One display: crosvm would offer the guest 16 scanouts (16 hidden windows, 16 KMS connectors).
    let (width, height) = (spec.width, spec.height);
    let size = match spec.display_hz() {
        60 => format!("width={width},height={height},max-num-displays=1"),
        hz => format!(
            "displays=[[mode=windowed[{width},{height}],refresh-rate={hz}]],max-num-displays=1"
        ),
    };
    match spec.graphics {
        Graphics::Auto => Err("the graphics mode `auto` was not resolved".into()),
        Graphics::GuestCpu => Ok(format!("backend=2d,{size}")),
        Graphics::Gpu => Ok(format!("backend=gfxstream,{size},{GFXSTREAM_GPU}")),
        Graphics::HostCpu => Ok(format!(
            "backend=gfxstream,{size},{GFXSTREAM_GPU},renderer-features=VulkanUseDedicatedAhbMemoryType:enabled"
        )),
    }
}

/// The input devices: the touchscreen, the keyboard and, when the device has one, the gamepad.
fn inputs(spec: &DeviceSpec) -> Vec<String> {
    let (width, height, touch) = (spec.width, spec.height, spec.pipe("touch"));
    let mut devices = vec![
        format!("multi-touch[path={touch},width={width},height={height},name=Luzarix Touchscreen]"),
        format!("keyboard[path={}]", spec.pipe("keyboard")),
    ];
    if spec.gamepad {
        let (pipe, file) = (spec.pipe(GAMEPAD), spec.file(GAMEPAD_FILE));
        let file = file.display();
        devices.push(format!("custom[path={pipe},config-path={file}]"));
    }
    let options = devices.into_iter();
    options.flat_map(|one| ["--input".into(), one]).collect()
}

/// crosvm's arguments (without the program).
pub fn command(
    spec: &DeviceSpec,
    disk: &Path,
    initrd: &Path,
    cmdline: &str,
) -> Result<Vec<OsString>, String> {
    let mut args: Vec<String> = [
        "--log-level",
        "info",
        "run-mp",
        "--hypervisor",
        "whpx",
        "--disable-sandbox",
        "--cpus",
    ]
    .iter()
    .map(|arg| (*arg).to_string())
    .collect();
    args.push(spec.cpus.to_string());
    args.extend([
        "--mem".into(),
        spec.memory_mib.to_string(),
        // The balloon device carries the guest's reports of free pages; it is never inflated.
        if spec.return_memory {
            "--balloon-page-reporting".into()
        } else {
            "--no-balloon".into()
        },
    ]);
    args.extend(["--host-guid".into(), spec.pipe_prefix(), "--serial".into()]);
    args.push(format!(
        "type=namedpipe,path={},num=1,console=true,earlycon=true",
        spec.pipe("ttyS0")
    ));
    args.extend(consoles(spec));
    args.extend(["--block".into(), format!("path={}", disk.display())]);
    for layer in &spec.layers {
        // sparse=false: crosvm marks a sparse disk file sparse, which needs write access.
        args.extend([
            "--block".into(),
            format!("path={},ro=true,sparse=false", layer.display()),
        ]);
    }
    args.extend(["--gpu".into(), gpu(spec)?]);
    args.extend(inputs(spec));
    args.extend(["--battery".into(), "type=goldfish".into()]);
    if let Some(pipe) = spec.control_pipe() {
        args.extend(["--socket".into(), pipe]);
    }
    args.extend([
        "--initrd".into(),
        initrd.display().to_string(),
        "-p".into(),
        cmdline.into(),
    ]);
    args.push(spec.image_dir.join("kernel").display().to_string());
    Ok(args.into_iter().map(OsString::from).collect())
}

/// The running crosvm; shared by the run and the handlers.
pub struct VmProcess {
    child: Mutex<Child>,
    pid: u32,
    crashes: CrashRecords,
}

impl VmProcess {
    /// Starts crosvm without a window, its output in `crosvm.log`, in the runtime pack's folder.
    pub fn start(spec: &DeviceSpec, args: Vec<OsString>) -> io::Result<VmProcess> {
        let log = File::create(spec.file(CROSVM_LOG))?;
        let mut command = Command::new(&spec.crosvm);
        command
            .args(args)
            .envs(environment(spec))
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log);
        if let Some(folder) = spec.crosvm.parent() {
            command.current_dir(folder);
        }
        no_window(&mut command);
        let crashes = CrashRecords::begin(&spec.device_dir);
        let child = command.spawn()?;
        Ok(VmProcess {
            pid: child.id(),
            child: Mutex::new(child),
            crashes,
        })
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// The exit code once crosvm ended.
    pub fn exit_code(&self) -> Option<i32> {
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        match child.try_wait() {
            Ok(Some(status)) => Some(status.code().unwrap_or(-1)),
            Ok(None) => None,
            Err(_) => Some(-1),
        }
    }

    /// Where the first process of crosvm crashed in this run.
    pub fn crash(&self) -> Option<String> {
        self.crashes.first()
    }

    pub fn running(&self) -> bool {
        self.exit_code().is_none()
    }

    /// Waits until crosvm ends; its exit code.
    pub fn wait(&self) -> i32 {
        loop {
            if let Some(code) = self.exit_code() {
                return code;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Ends crosvm and its device processes (the broker's children), waiting up to 10 s.
    pub fn stop(&self) {
        if !self.running() {
            return;
        }
        let pid = self.pid.to_string();
        let mut taskkill = Command::new("taskkill");
        taskkill
            .args(["/T", "/F", "/PID", &pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        no_window(&mut taskkill);
        if taskkill.status().is_err() {
            let _ = self
                .child
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .kill();
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.running() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(windows)]
pub(crate) fn no_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn no_window(_command: &mut Command) {}
