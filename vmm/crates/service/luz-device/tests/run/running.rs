// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One device run in a folder of its own, with hooks that note what they were told.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::sync::{Arc, Mutex, Weak};
use std::thread::{self, JoinHandle};

use luz_control::protocol::ErrorObject;
use luz_control::server::MethodTable;
use luz_device::device::Device;
use luz_device::drawing::{Drawing, GraphicsPolicy, ProcessorOnly};
use luz_device::log::{LOG_FILE, Log};
use luz_device::run::{EVENTS, Hooks, Service, run};
use luz_device::saved::KeepsState;
use luz_device::spec::DeviceSpec;
use serde_json::json;

use crate::client::Client;

/// The test program's argument for a device run in a process of its own: `<APART> <the test's folder>`.
pub const APART: &str = "run-apart";
const SPEC: &str = "apart.json";
const TOLD: &str = "apart.told";

/// What the run told its hooks, in order.
type Told = Arc<Mutex<Vec<String>>>;

fn tell(told: &Told, what: impl Into<String>) {
    told.lock().unwrap().push(what.into());
}

struct Follower(Told);

impl Service for Follower {
    fn start(
        &mut self,
        spec: &mut DeviceSpec,
        _log: &Log,
        methods: &mut MethodTable,
    ) -> Result<(), String> {
        if spec.name == "refused" {
            return Err("network: an upstream proxy needs luz-net".into());
        }
        spec.own_network = true;
        tell(&self.0, "start");
        methods.add_plain("vm.time.sync", || {
            Ok::<_, ErrorObject>(json!({"offset_ms_before": 0}))
        });
        Ok(())
    }
    fn attach(&mut self, device: &Arc<Device>) {
        assert!(device.process.running());
        assert!(device.spec.own_network, "what a service set at the start");
        device.keep_with(Box::new(Keeper(self.0.clone(), Arc::downgrade(device))));
        tell(&self.0, "attach");
    }
    fn booted(&mut self, _device: &Arc<Device>) {
        tell(&self.0, "booted");
    }
    fn stop(&mut self) {
        tell(&self.0, "stop");
    }
}

struct Keeper(Told, Weak<Device>);

impl Keeper {
    fn tell(&self, what: &str) {
        let still = self.1.upgrade().is_some_and(|device| device.stands_still());
        let still = if still { " (stands still)" } else { "" };
        tell(&self.0, format!("{what}{still}"));
    }
}

impl KeepsState for Keeper {
    fn stops(&self) {
        self.tell("stops");
    }
    fn save(&self, folder: &Path) -> std::io::Result<()> {
        self.tell("saved");
        fs::write(folder.join("follower"), "its state")
    }
    fn went_on(&self) {
        self.tell("went on");
    }
}

struct Policy(Told);

impl GraphicsPolicy for Policy {
    fn resolve(&self, spec: &DeviceSpec) -> Result<Drawing, String> {
        ProcessorOnly.resolve(spec)
    }
    fn record_loss(&self, _spec: &DeviceSpec, _drawing: &Drawing) -> u32 {
        tell(&self.0, "loss");
        1
    }
    fn record_failure(&self, _spec: &DeviceSpec, _drawing: &Drawing, cause: &str) {
        tell(&self.0, format!("failure: {cause}"));
    }
}

fn hooks(told: &Told) -> Hooks {
    Hooks {
        graphics: Box::new(Policy(told.clone())),
        services: vec![Box::new(Follower(told.clone()))],
        ..Hooks::default()
    }
}

/// The device of the folder `root`, in this process alone.
pub fn run_apart(root: &str) -> ExitCode {
    let root = Path::new(root);
    let spec = serde_json::from_str(&fs::read_to_string(root.join(SPEC)).unwrap()).unwrap();
    let told = Told::default();
    let code = run(spec, hooks(&told));
    fs::write(root.join(TOLD), told.lock().unwrap().join("\n")).unwrap();
    ExitCode::from(u8::try_from(code).unwrap())
}

enum Running {
    Here(JoinHandle<i32>),
    /// For a device that starts again: the endpoint of a run lives as long as its process.
    Apart(Apart),
}

struct Apart(Child);

/// A case that failed leaves nothing running.
impl Drop for Apart {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

pub struct Run {
    pub root: PathBuf,
    pub spec: DeviceSpec,
    told: Told,
    running: Option<Running>,
}

impl Run {
    /// Starts a device whose crosvm plays `how`.
    pub fn start(how: &str) -> Run {
        let root = std::env::temp_dir().join(format!("luz-run-{how}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let image = root.join("image");
        fs::create_dir_all(&image).unwrap();
        for name in ["vendor_ramdisk", "generic_ramdisk", "bootconfig.txt"] {
            fs::write(image.join(name), "").unwrap();
        }
        fs::write(image.join("cmdline.txt"), format!("play={how}\n")).unwrap();
        fs::create_dir_all(root.join("device")).unwrap();
        fs::write(
            root.join("device").join("os_disk.img"),
            "kept from the first start",
        )
        .unwrap();
        let spec: DeviceSpec = serde_json::from_value(json!({
            "uuid": format!("run-{how}-{}", std::process::id()), "name": how,
            "device_dir": root.join("device"), "image_dir": image,
            "crosvm": std::env::current_exe().unwrap(), "adb_public_key": "QAAAA key@host",
            "root": how != "no-root", "snapshots": how.starts_with("saved"),
        }))
        .unwrap();
        if spec.snapshots {
            return Run::apart(root, spec);
        }
        let told = Told::default();
        let (device, hooks) = (spec.clone(), hooks(&told));
        let running = Some(Running::Here(thread::spawn(move || run(device, hooks))));
        Run {
            root,
            spec,
            told,
            running,
        }
    }

    /// The same device again, with `change` made to its specification.
    pub fn again(self, change: impl FnOnce(&mut DeviceSpec)) -> Run {
        let mut spec = self.spec;
        change(&mut spec);
        Run::apart(self.root, spec)
    }

    fn apart(root: PathBuf, spec: DeviceSpec) -> Run {
        fs::write(root.join(SPEC), serde_json::to_string(&spec).unwrap()).unwrap();
        let mut program = Command::new(std::env::current_exe().unwrap());
        let child = program.arg(APART).arg(&root).spawn().unwrap();
        Run {
            root,
            spec,
            told: Told::default(),
            running: Some(Running::Apart(Apart(child))),
        }
    }

    pub fn client(&self) -> Client {
        Client::open(&self.spec.lvmp_pipe(), EVENTS)
    }

    pub fn end(&mut self) -> i32 {
        match self.running.take().unwrap() {
            Running::Here(thread) => thread.join().expect("the run"),
            Running::Apart(mut child) => {
                let code = child.0.wait().expect("the run").code().unwrap();
                let told = fs::read_to_string(self.root.join(TOLD)).unwrap();
                *self.told.lock().unwrap() = told.lines().map(String::from).collect();
                code
            }
        }
    }

    pub fn told(&self) -> Vec<String> {
        self.told.lock().unwrap().clone()
    }

    pub fn text(&self, name: &str) -> String {
        fs::read_to_string(self.spec.file(name)).unwrap_or_default()
    }

    /// Checks the log for `part` and removes the folder.
    pub fn finish(self, part: &str) {
        let log = self.text(LOG_FILE);
        assert!(log.contains(part), "no `{part}` in {log}");
        fs::remove_dir_all(&self.root).unwrap();
    }
}
