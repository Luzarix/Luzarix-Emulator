// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! crosvm's command line and variables against kept ones (`fixtures/assemble/expected.json`, see `assemble.rs`), for the
//! three ways a device draws.

#![cfg(windows)]

use std::collections::BTreeMap;
use std::path::Path;

use luz_device::spec::{DeviceSpec, Graphics};
use luz_device::vm;
use serde_json::{Value, json};

const EXPECTED: &str = include_str!("fixtures/assemble/expected.json");

fn device(uuid: &Value, fields: &Value) -> DeviceSpec {
    let mut spec = fields.clone();
    spec["uuid"] = uuid.clone();
    spec["name"] = json!("Parity");
    spec["device_dir"] = json!(r"D:\data\parity");
    spec["image_dir"] = json!(r"D:\images\one");
    spec["crosvm"] = json!(r"C:\data\crosvm.exe");
    serde_json::from_value(spec).expect("spec")
}

/// `arg` of the older runtime, a guest log's file replaced by its pipe.
fn as_pipe(spec: &DeviceSpec, arg: &str) -> String {
    for (port, name) in vm::GUEST_LOGS {
        let file = format!("type=file,path={}", spec.file(name).display());
        if let Some(rest) = arg.strip_prefix(&file) {
            let pipe = spec.pipe(&format!("hvc{port}"));
            return format!("type=namedpipe,path={pipe}{rest}");
        }
    }
    arg.into()
}

#[test]
fn starts_crosvm_as_ever() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let commands = expected["commands"].as_object().unwrap();
    assert_eq!(commands.len(), 3);
    for (name, command) in commands {
        let spec = device(&expected["spec"]["uuid"], &command["fields"]);
        let args = vm::command(
            &spec,
            Path::new(r"D:\data\parity\os_disk.img"),
            Path::new(r"D:\data\parity\initrd.img"),
            "bootconfig console=ttyS0",
        )
        .expect("command line");
        let args: Vec<&str> = args.iter().map(|arg| arg.to_str().unwrap()).collect();
        let wanted: Vec<&str> = command["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|arg| arg.as_str().unwrap())
            .collect();
        // The older runtime let crosvm write the guest's logs; here they are pipes, read into bounded logs.
        let wanted: Vec<String> = wanted.iter().map(|arg| as_pipe(&spec, arg)).collect();
        assert_eq!(args, wanted, "{name}");
        let mut env: BTreeMap<String, String> = vm::environment(&spec).into_iter().collect();
        // The older runtime did not ask for crash records.
        let folder = env.remove("LUZ_CRASH_DIR");
        assert_eq!(folder, Some(spec.device_dir.display().to_string()));
        assert_eq!(json!(env), command["env"], "{name}");
    }
}

#[test]
fn an_unresolved_graphics_mode_is_an_error() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let mut spec = device(&expected["spec"]["uuid"], &json!({"graphics": "auto"}));
    let paths = (Path::new("disk"), Path::new("initrd"));
    assert!(vm::command(&spec, paths.0, paths.1, "").is_err());
    spec.graphics = Graphics::GuestCpu;
    assert!(vm::command(&spec, paths.0, paths.1, "").is_ok());
}

#[test]
fn crosvm_is_told_where_the_sound_goes_when_it_can_be() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let sound = |fields: Value| {
        let spec = device(&expected["spec"]["uuid"], &fields);
        let env = vm::environment(&spec);
        let found = env.into_iter().find(|(name, _)| name == "LUZ_SOUND");
        found.map(|(_, value)| value)
    };
    assert_eq!(sound(json!({})), None);
    assert_eq!(sound(json!({"sound": "crosvm"})), None);
    assert_eq!(sound(json!({"sound": "off"})).as_deref(), Some("off"));
    let pipe = sound(json!({"sound": "runtime"})).expect("a pipe");
    assert!(
        pipe.starts_with(r"\\.\pipe\luzarix-") && pipe.ends_with("-sound"),
        "{pipe}"
    );
}

#[test]
fn a_device_that_returns_memory_has_a_balloon() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let arguments = |fields: Value| {
        let spec = device(&expected["spec"]["uuid"], &fields);
        vm::command(&spec, Path::new("disk"), Path::new("initrd"), "").expect("command line")
    };
    let returns = arguments(json!({"return_memory": true}));
    assert!(returns.iter().any(|arg| arg == "--balloon-page-reporting"));
    assert!(!returns.iter().any(|arg| arg == "--no-balloon"));
    assert!(arguments(json!({})).iter().any(|arg| arg == "--no-balloon"));
}

#[test]
fn a_120_hz_display_and_a_gamepad_are_told_to_crosvm() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let joined = |fields: Value| {
        let spec = device(&expected["spec"]["uuid"], &fields);
        let args = vm::command(&spec, Path::new("disk"), Path::new("initrd"), "").unwrap();
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        args.join(" ")
    };
    let usual = joined(json!({"refresh_hz": 30}));
    assert!(usual.contains("width=720,height=1280"), "{usual}");
    assert!(!usual.contains("custom["), "{usual}");
    let games = joined(json!({"refresh_hz": 120, "gamepad": true}));
    let display = "displays=[[mode=windowed[720,1280],refresh-rate=120]],max-num-displays=1";
    assert!(games.contains(display), "{games}");
    assert!(
        games.contains(r"custom[path=\\.\pipe\luzarix-") && games.contains("-gamepad,config-path="),
        "{games}"
    );
}
