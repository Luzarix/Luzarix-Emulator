// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The device runtime `luzvm` (ADR 0027): `luzvm run <device.json>` per device, and which one the
//! service uses.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use luz_api::types::host::HostGpu;
use luz_api::types::proxies::ProxyCheck;
use luz_api::types::session::Problem;
use luz_api::types::snapshots::SnapshotInfo;
use luz_library::settings::Settings;

use crate::proxy_check::{self, CheckError, Question};
use crate::runtime::{Launch, Runtime, SnapshotAction, ready};
use crate::spawn;
use crate::spec::PROXY_ENV;

/// The runtime's error output in the device folder.
const ERRORS: &str = "runtime.err";
/// The runtime's program, next to `luzd`.
pub const PROGRAM: &str = if cfg!(windows) { "luzvm.exe" } else { "luzvm" };

/// What keeps this computer itself from running devices.
pub type HostCheck = fn() -> Option<Problem>;

pub struct Luzvm {
    exe: PathBuf,
    host: HostCheck,
    settings: Settings,
    /// The service's cache folder: the runtime keeps its GPU check there (ADR 0018).
    cache_dir: PathBuf,
}

impl Luzvm {
    pub fn new(exe: PathBuf, settings: Settings, cache_dir: PathBuf) -> Luzvm {
        Luzvm {
            exe,
            host: || None,
            settings,
            cache_dir,
        }
    }

    fn command(&self, subcommand: &str) -> Command {
        let mut command = Command::new(&self.exe);
        command.arg(subcommand);
        command
    }
}

impl Runtime for Luzvm {
    fn name(&self) -> &'static str {
        "luzvm"
    }

    fn problems(&self) -> Vec<Problem> {
        let mut problems: Vec<Problem> = (self.host)().into_iter().collect();
        if !self.exe.is_file() {
            problems.push(Problem::new(
                "runtime_program",
                format!("no device runtime (luzvm) at {}", self.exe.display()),
            ));
        }
        problems.extend(self.settings.pack_problems());
        problems
    }

    fn launch(&self, launch: &Launch) -> Result<u32, String> {
        ready(&self.problems())?;
        let proxy = spawn::listed_proxy(launch)?;
        let spec = spawn::write_spec(launch, &self.settings, &self.cache_dir)?;
        let mut command = self.command("run");
        match proxy {
            Some(address) => command.env(PROXY_ENV, address),
            None => command.env_remove(PROXY_ENV),
        };
        command.arg(spec).current_dir(&launch.device_dir);
        spawn::detached(command, &launch.device_dir.join(ERRORS))
    }

    fn alive(&self, pid: u32) -> bool {
        luz_platform::shared::process_alive(pid)
    }

    fn kill(&self, pid: u32) {
        spawn::kill_tree(pid);
    }

    fn endpoint(&self, device_id: &str) -> String {
        format!(r"\\.\pipe\luzarix-vm-{device_id}")
    }

    fn last_error(&self, device_dir: &Path) -> Option<String> {
        let text = fs::read_to_string(device_dir.join(ERRORS)).ok()?;
        spawn::last_lines(&text)
    }

    fn clone_disks(&self, source_dir: &Path, target_dir: &Path) -> Result<(), String> {
        let mut command = self.command("clone");
        command.arg(source_dir).arg(target_dir);
        spawn::output(command, "the copy failed").map(|_| ())
    }

    fn snapshot(
        &self,
        action: SnapshotAction,
        device_dir: &Path,
        name: &str,
    ) -> Result<SnapshotInfo, String> {
        let mut command = self.command("snapshot");
        let verb = match action {
            SnapshotAction::Save => "save",
            SnapshotAction::Load => "load",
        };
        command.arg(verb).arg(device_dir).arg(name);
        let output = spawn::output(command, "the snapshot failed")?;
        serde_json::from_slice(&output).map_err(|e| format!("the runtime answered badly: {e}"))
    }

    fn graphics_check(&self, refresh: bool) -> Result<HostGpu, String> {
        let mut command = self.command("graphics");
        command
            .arg("check")
            .arg("--crosvm")
            .arg(spawn::crosvm(&self.settings)?)
            .arg("--cache")
            .arg(&self.cache_dir);
        if refresh {
            command.arg("--refresh");
        }
        let output = spawn::output(command, "the GPU check failed")?;
        serde_json::from_slice(&output).map_err(|e| format!("the GPU check answered badly: {e}"))
    }

    fn check_proxy(&self, question: &Question) -> Result<ProxyCheck, CheckError> {
        let crosvm = spawn::crosvm(&self.settings).map_err(CheckError::NotSupported)?;
        proxy_check::run(&crosvm, question)
    }
}

/// The runtime of this service: the `luzvm` that is `named` (the setting `runtime_exe`), else the one next to the program
/// `service`; either also when it is missing, the service then says so.
pub fn choose(
    settings: Settings,
    cache_dir: PathBuf,
    named: Option<PathBuf>,
    service: Option<&Path>,
    host: HostCheck,
) -> Arc<dyn Runtime> {
    let folder = service.and_then(Path::parent).unwrap_or(Path::new(""));
    let exe = named.unwrap_or_else(|| folder.join(PROGRAM));
    Arc::new(Luzvm {
        host,
        ..Luzvm::new(exe, settings, cache_dir)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use luz_library::runtimes::RuntimeSource;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("luz-runner-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn settings(root: &Path) -> Settings {
        Settings {
            images_dir: root.join("images"),
            runtime_dir: root.join("runtime"),
            pack: RuntimeSource::Settings(root.join("crosvm.exe")),
        }
    }

    #[test]
    fn devices_run_on_the_named_luzvm_or_the_one_beside_the_service() {
        let dir = folder("installed");
        let service = dir.join(if cfg!(windows) { "luzd.exe" } else { "luzd" });
        let ids = |runtime: Arc<dyn Runtime>| -> Vec<String> {
            runtime.problems().into_iter().map(|p| p.id).collect()
        };
        let runtime =
            |settings, named| choose(settings, dir.clone(), named, Some(&service), || None);
        let installed = |settings| runtime(settings, None);
        let clean = Settings {
            pack: RuntimeSource::Installed(dir.join("runtime-packs")),
            ..settings(&dir)
        };
        // `luzvm` is missing: the service says what is wrong with the installation.
        let missing = ["runtime_program", "runtime_pack", "images_folder"];
        assert_eq!(ids(installed(clean.clone())), missing);
        fs::write(dir.join(PROGRAM), b"").unwrap();
        assert_eq!(
            ids(installed(clean.clone())),
            ["runtime_pack", "images_folder"]
        );
        // The setting wins over the neighbour.
        let named = Some(dir.join("elsewhere").join(PROGRAM));
        assert_eq!(ids(runtime(clean, named)), missing);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn says_what_is_missing() {
        let dir = folder("problems");
        let runtime = Luzvm::new(dir.join(PROGRAM), settings(&dir), dir.clone());
        let problems = ready(&runtime.problems()).unwrap_err();
        assert!(problems.contains("no device runtime (luzvm)"), "{problems}");
        assert!(problems.contains("no crosvm at"), "{problems}");
        fs::create_dir_all(dir.join("images")).unwrap();
        fs::write(dir.join(PROGRAM), b"").unwrap();
        fs::write(dir.join("crosvm.exe"), b"").unwrap();
        assert_eq!(runtime.problems(), []);
        let host = || Some(Problem::new("hypervisor_feature", "no hypervisor"));
        let runtime = Luzvm { host, ..runtime };
        assert_eq!(ready(&runtime.problems()), Err("no hypervisor".into()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_end_of_the_error_output_is_read() {
        let dir = folder("errors");
        let runtime = Luzvm::new(dir.join(PROGRAM), settings(&dir), dir.clone());
        assert_eq!(runtime.last_error(&dir), None);
        fs::write(dir.join(ERRORS), "a\nb\n\nc\nd\n").unwrap();
        assert_eq!(runtime.last_error(&dir).as_deref(), Some("b\nc\nd"));
        fs::remove_dir_all(dir).unwrap();
    }
}
