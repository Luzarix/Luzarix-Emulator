// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a client over the network may do (ADR 0031) and with which token (ADR 0044). Every method and event of `lea/1`,
//! every LVMP method `device.call` can carry and every LVMP event `device.subscribe` can name is in a table with the
//! decision; what is in none is refused, and the tests fail until somebody decides.

mod client;
mod place;
mod shown;
#[cfg(test)]
mod tests;

use luz_api::types::access::Rights;

pub(crate) use client::{Grant, Remote, hex};
pub(crate) use place::Place;
pub(crate) use shown::Subject;

use About::{All, Device, Filtered, Service};
use May::{From, Never};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum May {
    /// With a token of this level or a higher one.
    From(Rights, About),
    /// With no token; the reason is for people.
    Never(&'static str),
}

/// What a method or an event is about: a token with a list of devices has the first three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum About {
    /// What the service and its computer are.
    Service,
    /// A list without the devices the client does not have.
    Filtered,
    /// One device, or a stream of one. The method itself looks for it among those of the client (`Context::resolve`).
    Device,
    /// All devices or none: images, layers, downloads.
    All,
}

type Row = (&'static str, May);

const fn view(about: About) -> May {
    From(Rights::View, about)
}

const fn control(about: About) -> May {
    From(Rights::Control, about)
}

/// A token with this level is always for all devices.
const MANAGE: May = From(Rights::Manage, All);

const HERE: May = Never("access is given on the computer of the service itself");
const PATH: May = Never("it reads a path of the computer of the service");
const ANSWERS_PATHS: May = Never("it answers paths of the computer of the service");
const SCREEN: May =
    Never("it works on the computer of the service only; `stream.start` sends the screen");
const FILES: May = Never("it sends files of the computer of the service into the device");
const MICROPHONE: May = Never("it opens the microphone or a file of the computer of the service");
const LISTEN: May =
    Never("the endpoint is a pipe of the computer of the service; `stream.start` sends the sound");
const CAMERA: May = Never("it shows a webcam or a file of the computer of the service");
const SNAPSHOT: May =
    Never("`snapshots.save`, `snapshots.load` and `snapshots.delete` of the service do it");

const METHODS: &[Row] = &[
    ("session.hello", view(Service)),
    ("service.info", view(Service)),
    (
        "service.shutdown",
        Never("nobody over the network could start the service again"),
    ),
    ("host.check", view(Service)),
    ("images.list", view(All)),
    ("images.info", view(All)),
    ("images.import", PATH),
    ("images.delete", MANAGE),
    ("layers.list", view(All)),
    ("layers.add", PATH),
    ("layers.delete", MANAGE),
    ("layers.refresh", MANAGE),
    ("layers.check", PATH),
    ("layers.build", PATH),
    ("layers.build_cancel", PATH),
    ("devices.list", view(Filtered)),
    ("devices.get", view(Device)),
    ("devices.create", MANAGE),
    ("devices.update", MANAGE),
    ("devices.delete", MANAGE),
    ("devices.clone", MANAGE),
    ("devices.start", control(Device)),
    ("devices.stop", control(Device)),
    ("devices.kill", control(Device)),
    ("devices.suspend", control(Device)),
    ("devices.diagnose", ANSWERS_PATHS),
    ("snapshots.list", view(Device)),
    ("snapshots.save", MANAGE),
    ("snapshots.load", MANAGE),
    ("snapshots.delete", MANAGE),
    ("device.call", view(Device)),
    ("device.subscribe", view(Device)),
    (
        "device.endpoint",
        Never("the endpoint is a pipe of the computer of the service"),
    ),
    ("stream.start", view(Device)),
    ("stream.stop", view(Device)),
    ("stream.list", view(Filtered)),
    ("catalog.list", MANAGE),
    ("images.pull", MANAGE),
    ("runtime.list", view(All)),
    ("runtime.pull", MANAGE),
    ("pull.cancel", MANAGE),
    ("network.operators", view(All)),
    ("profiles.list", view(All)),
    ("images.prepare", MANAGE),
    ("images.prepare_cancel", MANAGE),
    ("images.prepared_delete", MANAGE),
    ("proxies.list", MANAGE),
    ("proxies.add", MANAGE),
    ("proxies.import", MANAGE),
    ("proxies.update", MANAGE),
    ("proxies.delete", MANAGE),
    ("proxies.check", MANAGE),
    ("proxies.rotate", MANAGE),
    ("access.list", HERE),
    ("access.add", HERE),
    ("access.remove", HERE),
    ("access.set_network", HERE),
];

/// The LVMP methods inside `device.call`; all of them are about its device.
const DEVICE_METHODS: &[Row] = &[
    ("session.hello", Never("it is the service's own")),
    ("vm.status", view(Device)),
    ("vm.pause", control(Device)),
    ("vm.resume", control(Device)),
    ("vm.shutdown", MANAGE),
    ("vm.kill", MANAGE),
    ("vm.suspend", MANAGE),
    ("vm.stats", view(Device)),
    ("vm.power_mode.set", MANAGE),
    ("vm.time.sync", control(Device)),
    ("vm.health", view(Device)),
    ("snapshot.save", SNAPSHOT),
    ("snapshot.load", SNAPSHOT),
    ("snapshot.list", view(Device)),
    ("snapshot.delete", SNAPSHOT),
    ("snapshot.golden.prepare", SNAPSHOT),
    ("input.touch", control(Device)),
    ("input.key", control(Device)),
    ("input.text", control(Device)),
    ("input.gamepad", control(Device)),
    ("display.info", view(Device)),
    ("display.configure", control(Device)),
    ("display.rotate", control(Device)),
    ("display.stream.start", SCREEN),
    ("display.stream.stop", SCREEN),
    ("display.window.open", SCREEN),
    ("display.window.close", SCREEN),
    ("display.screenshot", SCREEN),
    ("display.frames", SCREEN),
    ("gnss.location.set", control(Device)),
    ("sensor.set", control(Device)),
    ("modem.sms.deliver", control(Device)),
    ("modem.call", control(Device)),
    ("sensor.model.set", control(Device)),
    ("sensor.model.status", view(Device)),
    ("battery.set", control(Device)),
    ("battery.status", view(Device)),
    ("modem.signal.set", control(Device)),
    ("modem.network.set", control(Device)),
    ("net.proxy.set", MANAGE),
    ("net.stats", view(Device)),
    ("net.status", view(Device)),
    ("net.conditions.set", control(Device)),
    ("net.conditions.status", view(Device)),
    ("agent.health", view(Device)),
    ("agent.root.set", MANAGE),
    ("agent.prop.apply", MANAGE),
    ("agent.locale.set", control(Device)),
    ("agent.timezone.set", control(Device)),
    ("agent.clipboard.get", control(Device)),
    ("agent.clipboard.set", control(Device)),
    ("agent.ui.tree", control(Device)),
    ("agent.google.id", control(Device)),
    ("agent.package.files", control(Device)),
    ("agent.package.read", control(Device)),
    ("agent.trace", ANSWERS_PATHS),
    ("audio.status", view(Device)),
    ("audio.output.set", MANAGE),
    ("audio.input.set", MICROPHONE),
    ("audio.listen", LISTEN),
    ("camera.status", view(Device)),
    ("camera.source.set", CAMERA),
    ("camera.webcams", CAMERA),
    ("biometric.status", view(Device)),
    ("biometric.touch", control(Device)),
    ("app.install", FILES),
    ("file.put", FILES),
    ("transfer.cancel", FILES),
    ("probe", MANAGE),
];

/// The events of `lea/1`. Progress names what only `manage` can begin, and for an import a path of this computer.
const EVENTS: &[Row] = &[
    ("device.added", view(Device)),
    ("device.updated", view(Device)),
    ("device.state", view(Device)),
    ("device.boot_progress", view(Device)),
    ("device.health", view(Device)),
    ("device.graphics", view(Device)),
    ("device.removed", view(Device)),
    ("device.event", view(Device)),
    ("image.added", view(All)),
    ("image.removed", view(All)),
    ("image.import_progress", MANAGE),
    ("layer.added", view(All)),
    ("layer.removed", view(All)),
    ("layer.add_progress", MANAGE),
    ("stream.state", view(Device)),
    ("pull.progress", MANAGE),
    ("image.updated", view(All)),
    ("image.prepare_progress", MANAGE),
    ("proxy.changed", MANAGE),
];

/// The LVMP events of `device.subscribe`.
const DEVICE_EVENTS: &[Row] = &[
    ("vm.state_changed", view(Device)),
    ("vm.boot_completed", view(Device)),
    ("vm.boot_progress", view(Device)),
    ("vm.guest_panic", view(Device)),
    ("vm.health_issue", view(Device)),
    ("agent.health_changed", view(Device)),
    ("agent.clipboard_changed", control(Device)),
    ("audio.changed", view(Device)),
    ("camera.changed", view(Device)),
    ("display.changed", view(Device)),
    ("display.stream_stopped", view(Device)),
    ("transfer.progress", view(Device)),
];
