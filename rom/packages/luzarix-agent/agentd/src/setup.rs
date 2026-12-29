// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a layer made from a recipe asks the device to do (ADR 0033, image feature `layer_setup`): `setup/setup.json`
//! (`luz_setup` 1.0) beside the layer's `product/` and `system_ext/`, with APK files and scripts.
//!
//! - Properties: with the mounts of the layers, before the first app starts (`luzarix-agentd layers`). `persist.*` once
//!   per build of the layer, so that a later change made on the device stays; the others at every start.
//! - After the boot, in the daemon: settings, apps and `first_start` scripts once per build, then the `every_start`
//!   scripts. The lowest layer comes first, so the top one has the last word.
//!
//! What a build has done is kept in `/data/luzarix/setup/<build>`, a line per step. A step that fails is logged and holds
//! nothing up.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::layers::ROOT;
use crate::log;
use crate::ops::{booted, run};
use crate::pm::{self, Pm};
use crate::setup_manifest::{App, Script, Setup, read};
use crate::setup_script;

const DONE: &str = "/data/luzarix/setup";
/// In `/mnt`, which is empty at every start: scripts run once per start, also when the agent starts again.
const STARTED: &str = "/mnt/luzarix/setup-started";
const BOOT_POLL: Duration = Duration::from_secs(1);

/// Runs a program with its arguments.
type Run<'a> = &'a dyn Fn(&str, &[&str]) -> Result<(), String>;

/// What the steps run on; tests put a stand-in here.
struct Device<'a> {
    run: Run<'a>,
    pm: &'a dyn Pm,
    shell: &'a str,
    done: &'a Path,
}

/// The steps a build has done on this device.
struct Done {
    path: PathBuf,
    steps: BTreeSet<String>,
}

impl Done {
    fn open(folder: &Path, build: &str) -> Done {
        let path = folder.join(build);
        let steps = fs::read_to_string(&path).unwrap_or_default().lines().map(str::to_owned).collect();
        Done { path, steps }
    }

    fn has(&self, step: &str) -> bool {
        self.steps.contains(step)
    }

    /// On the disk before it returns; `false`: it could not be kept.
    fn add(&mut self, step: &str) -> bool {
        self.steps.insert(step.to_owned());
        let kept = self.write(step);
        if let Err(error) = &kept {
            log(&format!("setup: {}: {error}", self.path.display()));
        }
        kept.is_ok()
    }

    fn write(&self, step: &str) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = OpenOptions::new().append(true).create(true).open(&self.path)?;
        file.write_all(format!("{step}\n").as_bytes())?;
        file.sync_all()
    }
}

/// The properties of the layers at `roots`; called once they are mounted, before the first app starts.
pub fn properties(roots: &[String]) {
    let roots: Vec<PathBuf> = roots.iter().map(PathBuf::from).collect();
    set_properties(&read(&roots), &device());
}

fn set_properties(setups: &[Setup], device: &Device) {
    let mut values: BTreeMap<&str, &str> = BTreeMap::new();
    let mut once: Vec<Done> = Vec::new();
    for setup in setups {
        let done = Done::open(device.done, &setup.build);
        let kept = done.has("properties");
        for (name, value) in &setup.properties {
            if kept && name.starts_with("persist.") {
                // The device's own value since then; a layer below does not change it either.
                values.remove(name.as_str());
            } else {
                values.insert(name, value);
            }
        }
        if !kept && setup.properties.iter().any(|(name, _)| name.starts_with("persist.")) {
            once.push(done);
        }
    }
    for (name, value) in values {
        if let Err(error) = (device.run)("/system/bin/setprop", &[name, value]) {
            log(&format!("setup: {name}: {error}"));
        }
    }
    for mut done in once {
        done.add("properties");
    }
}

fn device() -> Device<'static> {
    Device {
        run: &|program, args| run(program, args).map(|_| ()).map_err(|(_, error)| error),
        pm: &pm::System,
        shell: "/system/bin/sh",
        done: Path::new(DONE),
    }
}

/// Starts the part after the boot; a device without such layers has nothing to wait for.
pub fn start() {
    let count = fs::read_dir(ROOT).map_or(0, |entries| entries.count());
    let roots: Vec<PathBuf> = (0..count).map(|index| Path::new(ROOT).join(index.to_string())).collect();
    let setups = read(&roots);
    if setups.is_empty() {
        return;
    }
    thread::spawn(move || {
        while !booted() {
            thread::sleep(BOOT_POLL);
        }
        match OpenOptions::new().write(true).create_new(true).open(STARTED) {
            Ok(_) => after_boot(&setups, &device()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => log(&format!("setup: {STARTED}: {error}")),
        }
    });
}

fn after_boot(setups: &[Setup], device: &Device) {
    for setup in setups {
        first_start(setup, device);
    }
    for (setup, script) in setups.iter().flat_map(|setup| setup.scripts.iter().map(move |script| (setup, script))) {
        if !script.first_start {
            run_script(setup, script, device);
        }
    }
}

/// What is done once per build. What was cut short by a power-off goes on at the next start.
fn first_start(setup: &Setup, device: &Device) {
    let mut done = Done::open(device.done, &setup.build);
    if !setup.settings.is_empty() && !done.has("settings") {
        for (namespace, key, value) in &setup.settings {
            if let Err(error) = (device.run)("/system/bin/cmd", &["settings", "put", namespace, key, value]) {
                log(&format!("setup: {}: the setting {key}: {error}", setup.name));
            }
        }
        done.add("settings");
    }
    for (index, app) in setup.apps.iter().enumerate() {
        let step = format!("app {index}");
        if done.has(&step) {
            continue;
        }
        match install(app, device.pm) {
            Ok(()) => {
                log(&format!("setup: {}: installed {}", setup.name, app.package));
                done.add(&step);
            }
            // Tried again at the next start: the reason is often the space of the disk.
            Err(error) => log(&format!("setup: {}: {}: {error}", setup.name, app.package)),
        }
    }
    for (index, script) in setup.scripts.iter().enumerate().filter(|(_, script)| script.first_start) {
        let step = format!("script {index}");
        // Kept before it runs: a script that restarts the device must not do so at every start.
        if !done.has(&step) && done.add(&step) {
            run_script(setup, script, device);
        }
    }
}

fn run_script(setup: &Setup, script: &Script, device: &Device) {
    let label = format!("setup: {}: {}", setup.name, script.name);
    let result = setup_script::run(device.shell, &script.file, script.timeout, &mut |line| log(&format!("{label}: {line}")));
    match result {
        Ok(()) => log(&format!("{label}: done")),
        Err(error) => log(&format!("{label}: {error}")),
    }
}

/// Installs the files of one app as `pm install` does, in one session.
fn install(app: &App, pm: &dyn Pm) -> Result<(), String> {
    let size_of = |file: &PathBuf| fs::metadata(file).map(|m| m.len()).map_err(|e| format!("{}: {e}", file.display()));
    let sizes = app.files.iter().map(size_of).collect::<Result<Vec<u64>, String>>()?;
    let session = pm.create(sizes.iter().sum())?;
    let written = app.files.iter().zip(sizes).try_for_each(|(file, size)| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let mut sink = pm.writer(session, &name, size)?;
        copy(file, &mut *sink).map_err(|e| format!("{name}: {e}"))?;
        sink.finish()
    });
    written.and_then(|()| pm.commit(session)).inspect_err(|_| pm.abandon(session))
}

fn copy(file: &Path, sink: &mut dyn pm::Sink) -> io::Result<()> {
    let mut source = File::open(file)?;
    let mut part = vec![0; 256 * 1024];
    loop {
        match source.read(&mut part)? {
            0 => return Ok(()),
            read => sink.write(&part[..read])?,
        }
    }
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
