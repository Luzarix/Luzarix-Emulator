// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the service's end-to-end tests share: a service on its own endpoint with a runtime without VMs, clients,
//! a device config, event helpers.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use luz_api_client::Client;
use luz_library::paths::DataDirs;
use luz_library::runtimes::RuntimeSource;
use luz_library::settings::Settings;
use luz_platform::pipe::PipeListener;
use luz_server::connection;
use luz_server::service::Service;
use serde_json::{Value, json};

pub const EVENTS: [&str; 5] = [
    "device.added",
    "device.updated",
    "device.state",
    "device.boot_progress",
    "device.removed",
];
pub const WAIT: Duration = Duration::from_secs(10);

pub struct Setup {
    pub root: PathBuf,
    pub endpoint: String,
    pub service: Arc<Service>,
}

impl Drop for Setup {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

/// A service on its own endpoint, with one installed image, serving in the background.
pub fn service(tag: &str) -> Setup {
    service_with(tag, |_, _| {})
}

/// [`service`] after `prepare` changed the settings or put files under the service's root.
pub fn service_with(tag: &str, prepare: impl FnOnce(&Path, &mut Settings)) -> Setup {
    let root = std::env::temp_dir().join(format!("luz-server-{tag}-{}", std::process::id()));
    let image = root.join("images").join("android-17-x86_64-luz");
    fs::create_dir_all(&image).expect("image folder");
    let pack = r#"{"kind":"image","version":"2026.12.6","platform":{"arch":"x86_64"},
        "android":{"version":"17","api_level":37,"variant":"luz"},"files":[{"size_bytes":1}]}"#;
    fs::write(image.join("pack.json"), pack).expect("pack");
    fs::write(
        image.join("wallpapers.json"),
        r#"{"variants":["aurora","flow","modules"],"calm":["aurora","flow"]}"#,
    )
    .expect("wallpapers");
    let mut settings = Settings {
        images_dir: root.join("images"),
        runtime_dir: root.clone(),
        pack: RuntimeSource::Settings(root.join("crosvm.exe")),
    };
    prepare(&root, &mut settings);
    let service = Service::new(
        DataDirs::under(&root),
        settings,
        Arc::new(luz_runner::fake::FakeRuntime::new(tag)),
    );
    let endpoint = format!(r"\\.\pipe\luz-server-test-api-{tag}-{}", std::process::id());
    let mut listener = PipeListener::bind(&endpoint).expect("endpoint");
    let serving = service.clone();
    thread::spawn(move || {
        while let Ok(stream) = listener.accept() {
            let service = serving.clone();
            thread::spawn(move || connection::serve(&service, stream));
        }
    });
    Setup {
        root,
        endpoint,
        service,
    }
}

pub fn client(setup: &Setup, name: &str) -> Client {
    Client::connect_to(&setup.endpoint, name, &EVENTS, WAIT).expect("client")
}

pub fn config() -> Value {
    json!({ "luz_config": "1.1", "profile": "testing", "image": { "id": "android-17-x86_64-luz" } })
}

pub fn kind(result: Result<Value, luz_api_client::RpcError>) -> String {
    result.err().map(|e| e.kind).unwrap_or_default()
}

pub fn state_event(client: &Client, state: &str) -> Value {
    let found = client.wait_for(WAIT, |event, params| {
        event == "device.state" && params["state"] == state
    });
    found.unwrap_or_else(|| panic!("no device.state {state}")).1
}
