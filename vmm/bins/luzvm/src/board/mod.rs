// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The host services of the board `lvb-x86-64-minimal`: network, radio, input, GNSS, sensors,
//! battery, the agent and what follows it, plugged into the device run as one [`Service`].

mod cameras;
mod frozen;
mod guest;
mod host_files;
mod memory;
mod methods;
mod network;
mod parts;
mod power;
mod region;
mod saved;
mod sound;
#[cfg(test)]
mod tests;
mod through_agent;
mod videos;
mod viewers;

use std::io;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use luz_control::server::MethodTable;
use luz_device::device::Device;
use luz_device::log::Log;
use luz_device::run::{Hooks, Service};
use luz_device::spec::DeviceSpec;
use luz_links::NetStack;
use luz_video::VideoDecoding;

use crate::graphics::HostGraphics;
pub use network::PROXY_ENV;
use parts::Parts;
use power::Power;

/// How often the gamepad is looked at for a state that ran out.
const GAMEPAD_POLL: Duration = Duration::from_millis(250);

/// The running device, once the VM started; services made before it look here.
pub type DeviceSlot = Arc<OnceLock<Arc<Device>>>;

/// The hooks of a device run: this host's graphics, the board's services, the host probe. `proxy`: the address of the
/// device's proxy when that is one of the service's list ([`PROXY_ENV`]).
pub fn hooks(proxy: Option<String>) -> Result<Hooks, String> {
    let power: Arc<OnceLock<Power>> = Arc::default();
    let videos: Arc<OnceLock<Arc<VideoDecoding>>> = Arc::default();
    let board = Board {
        slot: DeviceSlot::default(),
        power: power.clone(),
        videos: videos.clone(),
        proxy,
        stack: None,
        parts: None,
    };
    Ok(Hooks {
        graphics: Box::new(HostGraphics::new().map_err(|e| format!("graphics: {e}"))?),
        services: vec![Box::new(board)],
        probe: Some(Arc::new(luz_probe::run_all)),
        power: Some(Arc::new(move || power.get().and_then(Power::status))),
        video: Some(Arc::new(move || {
            videos.get().map(|videos| videos::status(videos.status()))
        })),
    })
}

struct Board {
    slot: DeviceSlot,
    power: Arc<OnceLock<Power>>,
    videos: Arc<OnceLock<Arc<VideoDecoding>>>,
    /// Taken at the start.
    proxy: Option<String>,
    /// Set as soon as it runs: a start that fails after it still ends `luz-net`.
    stack: Option<Arc<NetStack>>,
    parts: Option<Arc<Parts>>,
}

impl Service for Board {
    fn start(
        &mut self,
        spec: &mut DeviceSpec,
        log: &Log,
        methods: &mut MethodTable,
    ) -> Result<(), String> {
        let requested = Some(&spec.network).filter(|network| network.is_object());
        let net = luz_signals::network::resolve(&spec.device_dir, requested)
            .map_err(|e| format!("network: {e}"))?;
        let proxy = self.proxy.take();
        self.stack = network::start(spec, &net, log, proxy).map_err(|e| format!("network: {e}"))?;
        let parts = Parts::open(spec, log, net, self.stack.clone(), &self.slot)?;
        parts.serve(spec).map_err(|error| match error.kind() {
            // Said to the user as it is: only a port of the device can be taken.
            io::ErrorKind::AddrInUse => error.to_string(),
            _ => format!("board channels: {error}"),
        })?;
        let parts = Arc::new(parts);
        methods::add(methods, &parts);
        let _ = self.power.set(parts.power.clone());
        if let Some(videos) = &parts.videos {
            let _ = self.videos.set(videos.clone());
        }
        self.parts = Some(parts);
        Ok(())
    }

    fn attach(&mut self, device: &Arc<Device>) {
        let _ = self.slot.set(device.clone());
        let Some(parts) = &self.parts else {
            return;
        };
        let stopping = parts.stopping.clone();
        device.when_stopping(Box::new(move || stopping.set()));
        device.keep_with(Box::new(saved::SameAndroid(parts.clone())));
        if !device.spec.adb_public_key.trim().is_empty() {
            let (parts, device) = (parts.clone(), device.clone());
            spawn("adb-key", move || guest::trust_computer(&parts, &device));
        }
        let clock = parts.clone();
        spawn("time-sync", move || clock.clock.run(&clock.stopping));
        if parts.gamepad.is_some() {
            let parts = parts.clone();
            spawn("gamepad", move || watch_gamepad(&parts));
        }
    }

    fn booted(&mut self, device: &Arc<Device>) {
        if let Some(parts) = &self.parts {
            parts.sensors.go_on();
            let (parts, device) = (parts.clone(), device.clone());
            spawn("agent-setup", move || guest::settle(&parts, &device));
        }
    }

    fn stop(&mut self) {
        if let Some(parts) = &self.parts {
            parts.stopping.set();
        }
        if let Some(stack) = self.stack.take() {
            stack.stop();
        }
    }
}

/// Lets go of what a client that is gone holds on the gamepad.
fn watch_gamepad(parts: &Parts) {
    while let (Some(gamepad), false) = (&parts.gamepad, parts.stopping.wait(GAMEPAD_POLL)) {
        gamepad.release_old(Instant::now());
    }
}

/// A named thread of the runtime; one the host refuses leaves the device without that service.
fn spawn(name: &str, body: impl FnOnce() + Send + 'static) {
    let _ = thread::Builder::new().name(name.into()).spawn(body);
}
