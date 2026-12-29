// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A service in this process with a runtime without VMs, and the program run against it.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::thread;

use luz_library::paths::DataDirs;
use luz_library::runtimes::RuntimeSource;
use luz_library::settings::Settings;
use luz_platform::pipe::PipeListener;
use luz_runner::fake::FakeRuntime;
use luz_server::connection;
use luz_server::service::Service;
use serde_json::Value;

pub struct Setup {
    pub root: PathBuf,
    pub endpoint: String,
}

impl Drop for Setup {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

pub fn service(tag: &str) -> Setup {
    service_with(tag, |_, _| {})
}

/// [`service`] after `prepare` changed the settings or put files into the service's folders.
pub fn service_with(tag: &str, prepare: impl FnOnce(&DataDirs, &mut Settings)) -> Setup {
    let root = std::env::temp_dir().join(format!("luzctl-{tag}-{}", std::process::id()));
    let image = root.join("images").join("android-17-x86_64-luz");
    fs::create_dir_all(&image).expect("image folder");
    let pack = r#"{"kind":"image","version":"2026.12.6","platform":{"arch":"x86_64"},
        "android":{"version":"17","api_level":37,"variant":"luz"},"files":[{"size_bytes":1}]}"#;
    fs::write(image.join("pack.json"), pack).expect("pack");
    let mut settings = Settings {
        images_dir: root.join("images"),
        runtime_dir: root.clone(),
        pack: RuntimeSource::Settings(root.join("crosvm.exe")),
    };
    let runtime = Arc::new(FakeRuntime::new(&format!("luzctl-{tag}")));
    let dirs = DataDirs::under(&root);
    prepare(&dirs, &mut settings);
    let service = Service::new(dirs, settings, runtime);
    let endpoint = format!(r"\\.\pipe\luzctl-test-{tag}-{}", std::process::id());
    let mut listener = PipeListener::bind(&endpoint).expect("endpoint");
    thread::spawn(move || {
        while let Ok(stream) = listener.accept() {
            let service = service.clone();
            thread::spawn(move || connection::serve(&service, stream));
        }
    });
    Setup { root, endpoint }
}

/// Runs `luzctl` with `args`; returns its exit code and output.
pub fn luzctl(setup: &Setup, args: &str) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_luzctl"))
        .args(args.split(' '))
        .env("LUZD_ENDPOINT", &setup.endpoint)
        .output()
        .expect("luzctl runs");
    let text = String::from_utf8_lossy(&output.stdout).to_string()
        + &String::from_utf8_lossy(&output.stderr);
    (
        output.status.code().unwrap_or(-1),
        text.trim_end().to_string(),
    )
}

pub fn json(setup: &Setup, args: &str) -> Value {
    let (code, text) = luzctl(setup, &format!("--json {args}"));
    assert_eq!(code, 0, "{args}: {text}");
    serde_json::from_str(&text).expect("JSON output")
}
