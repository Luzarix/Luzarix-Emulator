// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The graphics choice of `luz-graphics` (ADR 0018) as the run's policy and as the subcommands `graphics check` and
//! `gpu-probe`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use luz_device::drawing::{Drawing, GraphicsPolicy};
use luz_device::spec::{DeviceSpec, Graphics};
use luz_graphics::{BACKEND, Device, Mode, Resolution, SystemHost, record_failure, record_loss};

/// This host's GPUs, checked by this program's own `gpu-probe` child.
fn host() -> io::Result<SystemHost> {
    Ok(SystemHost::new(std::env::current_exe()?))
}

fn backend_of(crosvm: &Path) -> PathBuf {
    crosvm.parent().unwrap_or(Path::new(".")).join(BACKEND)
}

/// `luzvm graphics check --crosvm <exe> --cache <folder> [--refresh]`: the host's GPU answer as one JSON line;
/// `None` for a wrong command line.
pub fn check(args: &[&str]) -> Option<Result<String, String>> {
    let (mut crosvm, mut cache, mut refresh) = (None, None, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match *arg {
            "--crosvm" => crosvm = Some(PathBuf::from(args.next()?)),
            "--cache" => cache = Some(PathBuf::from(args.next()?)),
            "--refresh" => refresh = true,
            _ => return None,
        }
    }
    let (crosvm, cache) = (crosvm?, cache?);
    Some(host().map_err(|e| e.to_string()).and_then(|host| {
        let found = luz_graphics::survey(&host, &backend_of(&crosvm), &cache, refresh);
        serde_json::to_string(&found).map_err(|e| e.to_string())
    }))
}

/// `luzvm gpu-probe <backend> <gpu index>`: the functional check in a process of its own (the parent chose the GPU
/// by the environment); its exit code. Nothing else may write to stdout.
pub fn probe(backend: &str) -> i32 {
    luz_graphics::probe_child(Path::new(backend), &mut io::stdout())
}

/// The policy of a device run; remembers its choice for the incidents after it.
pub struct HostGraphics {
    host: SystemHost,
    resolved: Mutex<Option<Resolution>>,
}

impl HostGraphics {
    pub fn new() -> io::Result<HostGraphics> {
        Ok(HostGraphics {
            host: host()?,
            resolved: Mutex::new(None),
        })
    }

    fn resolved(&self) -> Option<Resolution> {
        self.resolved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

fn device(spec: &DeviceSpec, requested: Mode) -> Device {
    let cache = spec.cache_dir.as_ref().unwrap_or(&spec.device_dir);
    Device {
        requested,
        backend: backend_of(&spec.crosvm),
        cache: cache.clone(),
    }
}

fn requested(graphics: Graphics) -> Mode {
    match graphics {
        Graphics::Auto => Mode::Auto,
        Graphics::Gpu => Mode::Gpu,
        Graphics::HostCpu => Mode::HostCpu,
        Graphics::GuestCpu => Mode::GuestCpu,
    }
}

fn drawing(found: &Resolution) -> Result<Drawing, String> {
    let mode = match found.mode {
        Mode::Gpu => Graphics::Gpu,
        Mode::HostCpu => Graphics::HostCpu,
        Mode::GuestCpu => Graphics::GuestCpu,
        Mode::Auto => return Err("the graphics mode was not resolved".into()),
    };
    let status = serde_json::to_value(found).and_then(serde_json::from_value);
    Ok(Drawing {
        mode,
        gpu_index: found
            .gpu
            .as_ref()
            .filter(|_| mode == Graphics::Gpu)
            .map(|gpu| gpu.index),
        status: status.map_err(|error| format!("graphics status: {error}"))?,
    })
}

impl GraphicsPolicy for HostGraphics {
    fn resolve(&self, spec: &DeviceSpec) -> Result<Drawing, String> {
        let device = device(spec, requested(spec.graphics));
        let found = luz_graphics::resolve(&self.host, &device).map_err(|error| error.0)?;
        let drawing = drawing(&found)?;
        *self.resolved.lock().unwrap_or_else(PoisonError::into_inner) = Some(found);
        Ok(drawing)
    }

    fn record_loss(&self, spec: &DeviceSpec, _drawing: &Drawing) -> u32 {
        self.resolved().map_or(0, |found| {
            let losses = record_loss(&self.host, &device(spec, found.requested), &found);
            u32::try_from(losses).unwrap_or(u32::MAX)
        })
    }

    fn record_failure(&self, spec: &DeviceSpec, _drawing: &Drawing, cause: &str) {
        if let Some(found) = self.resolved() {
            record_failure(&self.host, &device(spec, found.requested), &found, cause);
        }
    }
}

#[cfg(test)]
mod tests {
    use luz_control::protocol::types::graphics::{GraphicsChoice, GraphicsMode};
    use serde_json::json;

    use super::*;

    fn spec(graphics: &str) -> DeviceSpec {
        serde_json::from_value(
            json!({"uuid": "u", "name": "n", "device_dir": "no-device", "image_dir": "no-image",
            "crosvm": "no-pack/crosvm.exe", "graphics": graphics}),
        )
        .expect("spec")
    }

    #[test]
    fn a_pack_without_the_backend_draws_on_the_processor_or_refuses() {
        let policy = HostGraphics::new().unwrap();
        let drawing = policy.resolve(&spec("auto")).unwrap();
        assert_eq!(drawing.mode, Graphics::GuestCpu);
        assert_eq!(drawing.gpu_index, None);
        assert_eq!(drawing.status.requested, GraphicsChoice::Auto);
        assert_eq!(drawing.status.mode, GraphicsMode::GuestCpu);
        assert_eq!(policy.record_loss(&spec("auto"), &drawing), 0);
        let refused = policy.resolve(&spec("gpu")).unwrap_err();
        assert!(refused.contains("gfxstream backend"), "{refused}");
        assert_eq!(
            policy.resolve(&spec("guest-cpu")).unwrap().status.reason,
            "chosen"
        );
    }

    #[test]
    fn a_wrong_command_line_is_no_check() {
        assert!(check(&["--crosvm", "c.exe"]).is_none());
        assert!(check(&["--crosvm", "c.exe", "--cache"]).is_none());
        assert!(check(&["--cache", "c", "--faster"]).is_none());
    }
}
